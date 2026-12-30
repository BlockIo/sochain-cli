//! End-to-end tests: the real binary against a local mock of the API.
//!
//! The binary only accepts a different API base in debug builds, so these
//! tests are skipped under `--release`.
#![cfg(debug_assertions)]

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};
use std::thread;

use assert_cmd::Command;
use predicates::prelude::*;
use serde_json::{Value, json};
use tempfile::TempDir;

const HASH: &str = "00000000000000000000ae63ac51b71f605ca502649009a2793fd5fce070ce5a";
const TXID: &str = "5420695c11ddebff09fd2786c16b8481b2187cb750458880ddd9e71cbf0da0e8";
const ADDR: &str = "bc1qxy2kgdygjrsqtzq2n0yrf2493p83kkfjhx0wlh";
const OTHER: &str = "bc1q4599jxvf9hj4m84lfdll26jjzxgrrep33j36t9";
const KEY: &str = "test-key-0123456789";

struct Reply {
    status: u16,
    headers: Vec<(&'static str, String)>,
    content_type: &'static str,
    body: String,
}

fn reply(status: u16, body: Value) -> Reply {
    Reply {
        status,
        headers: vec![],
        content_type: "application/json",
        body: body.to_string(),
    }
}

fn ok(data: Value) -> Reply {
    reply(200, json!({ "status": "success", "data": data }))
}

fn fail(status: u16, message: &str) -> Reply {
    reply(
        status,
        json!({ "status": "fail", "data": { "error_message": message } }),
    )
}

fn with_header(mut r: Reply, name: &'static str, value: &str) -> Reply {
    r.headers.push((name, value.to_owned()));
    r
}

/// One request as the mock saw it.
#[derive(Debug, Clone)]
struct Seen {
    method: String,
    body: Option<Value>,
    path: String,
    /// Header names lower-cased.
    headers: Vec<(String, String)>,
}

impl Seen {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.as_str())
    }
}

/// Serves `replies` in order, one per request, and records each request.
struct Mock {
    base: String,
    seen: Arc<Mutex<Vec<Seen>>>,
}

impl Mock {
    fn paths(&self) -> Vec<String> {
        self.seen
            .lock()
            .unwrap()
            .iter()
            .map(|s| s.path.clone())
            .collect()
    }

    fn request(&self, i: usize) -> Seen {
        self.seen.lock().unwrap()[i].clone()
    }
}

fn mock(replies: Vec<Reply>) -> Mock {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let seen = Arc::new(Mutex::new(Vec::new()));
    let log = seen.clone();
    thread::spawn(move || {
        for r in replies {
            let (mut stream, _) = listener.accept().unwrap();
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut request_line = String::new();
            reader.read_line(&mut request_line).unwrap();
            let path = request_line
                .split_whitespace()
                .nth(1)
                .unwrap_or("")
                .to_owned();
            let mut headers = vec![];
            let mut line = String::new();
            while reader.read_line(&mut line).unwrap() > 2 {
                if let Some((k, v)) = line.trim_end().split_once(':') {
                    headers.push((k.to_ascii_lowercase(), v.trim().to_owned()));
                }
                line.clear();
            }
            let method = request_line.split_whitespace().next().unwrap().to_owned();
            let mut seen = Seen {
                method,
                path,
                headers,
                body: None,
            };
            let length: usize = seen
                .header("content-length")
                .unwrap_or("0")
                .parse()
                .unwrap();
            if length > 0 {
                let mut body = vec![0; length];
                reader.read_exact(&mut body).unwrap();
                seen.body = Some(serde_json::from_slice(&body).unwrap());
            }
            log.lock().unwrap().push(seen);
            let mut head = format!(
                "HTTP/1.1 {} X\r\ncontent-type: {}\r\ncontent-length: {}\r\nconnection: close\r\n",
                r.status,
                r.content_type,
                r.body.len()
            );
            for (k, v) in &r.headers {
                head += &format!("{k}: {v}\r\n");
            }
            let _ = stream.write_all(format!("{head}\r\n{}", r.body).as_bytes());
        }
    });
    Mock { base, seen }
}

/// The binary pointed at the mock, with a private config folder and none of
/// the caller's SOCHAIN_* settings.
fn sochain(m: &Mock, config: &TempDir) -> Command {
    let mut cmd = Command::cargo_bin("sochain").unwrap();
    cmd.env("SOCHAIN_TEST_API_BASE", &m.base)
        .env("SOCHAIN_CONFIG_DIR", config.path())
        .env_remove("SOCHAIN_JSON")
        .env_remove("SOCHAIN_TIMEOUT")
        .env_remove("SOCHAIN_CURRENCY")
        .env_remove("SOCHAIN_API_KEY");
    cmd
}

fn config() -> TempDir {
    tempfile::tempdir().unwrap()
}

fn price() -> Value {
    json!({ "value": "80000.00000000", "currency": "USD" })
}

fn block() -> Value {
    json!({
        "height": 968995, "time": 1_790_598_850, "confirmations": 3, "num_txs": 4866,
        "version": 537395200, "nonce": 1971860836, "size": 1642284, "weight": 3994770,
        "hash": HASH, "previous_block_hash": HASH, "next_block_hash": null, "is_orphan": false,
        "difficulty": "132757073449487.5", "merkleroot": HASH, "reward": "3.12500000",
        "fees": "0.01661977", "value_out": "4710.77665999", "bits": "17021ec5",
        "txs": [TXID], "price": price()
    })
}

fn transaction() -> Value {
    json!({
        "hash": TXID, "confirmations": 0, "size": 470, "vsize": 308, "weight": 1229,
        "version": 2, "locktime": 0, "block_hash": null, "block_height": null,
        "time": 1_790_598_850, "inputs_n": 1, "outputs_n": 2, "inputs_value": "0.00112405",
        "outputs_value": "0.00111725", "fee": "0.00000680", "price": price(),
        "inputs": [{ "index": 0, "value": "0.00112405", "address": OTHER,
                     "scriptSig": { "hex": "", "asm": "" }, "witness": [],
                     "previous_output": { "hash": TXID, "index": 1 } }],
        "outputs": [
            { "index": 0, "value": "0.00000000", "address": "op_return", "type": "nulldata",
              "script": { "hex": "6a", "asm": "OP_RETURN" }, "spent": null, "is_change": null },
            { "index": 1, "value": "0.00111725", "address": ADDR, "type": "witness_v0_keyhash",
              "script": { "hex": "00", "asm": "0" }, "spent": null, "is_change": null }
        ]
    })
}

fn history_row(change: &str) -> Value {
    json!({
        "hash": TXID, "value_sent": "0.00000000", "value_received": change,
        "balance_change": change, "time": 1_790_598_850, "block": 968995, "price": price()
    })
}

#[test]
fn block_text_output_shows_full_hashes() {
    let m = mock(vec![ok(block())]);
    sochain(&m, &config())
        .args(["block", "BTC", "968995"])
        .assert()
        .success()
        .stdout(predicate::str::contains(
            "Bitcoin block 968,995 · 4,866 transactions",
        ))
        .stdout(predicate::str::contains(format!("Hash {HASH}")))
        .stdout(predicate::str::contains("4,710.78 BTC moved"))
        .stdout(predicate::str::contains("Price then 1 BTC = $80,000.00"))
        .stdout(predicate::str::contains("Next block not mined yet"));
    assert_eq!(m.paths(), ["/api/v3/block/BTC/968995"]);
}

#[test]
fn networks_are_case_insensitive() {
    let m = mock(vec![ok(
        json!({ "confirmed": "1.00000000", "unconfirmed": "0.00000000" }),
    )]);
    sochain(&m, &config())
        .args(["balance", "ltc", "LQTpS3VaYTjCr4s9Y1t5zbeY26zevf7Fb3"])
        .assert()
        .success()
        .stdout("Balance 1 LTC\n");
    assert_eq!(
        m.paths(),
        ["/api/v3/balance/LTC/LQTpS3VaYTjCr4s9Y1t5zbeY26zevf7Fb3"]
    );
}

#[test]
fn unknown_networks_are_rejected_locally() {
    let m = mock(vec![]);
    sochain(&m, &config())
        .args(["balance", "ETH", ADDR, "--json"])
        .assert()
        .code(2)
        .stdout("")
        .stderr(predicate::str::contains("\"code\":\"BAD_INPUT\""));
    assert!(m.paths().is_empty());
}

#[test]
fn latest_block_looks_up_the_best_hash_first() {
    let m = mock(vec![ok(json!({ "hash": HASH })), ok(block())]);
    sochain(&m, &config())
        .args(["block", "BTC", "latest"])
        .assert()
        .success();
    assert_eq!(
        m.paths(),
        [
            "/api/v3/best_block_hash/BTC".to_owned(),
            format!("/api/v3/block/BTC/{HASH}")
        ]
    );
}

#[test]
fn json_output_is_the_api_reply_unchanged() {
    let m = mock(vec![ok(block())]);
    let out = sochain(&m, &config())
        .args(["block", "BTC", "968995", "--json"])
        .output()
        .unwrap();
    assert!(out.status.success());
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v, json!({ "status": "success", "data": block() }));
    // Field order is kept too.
    let text = String::from_utf8(out.stdout).unwrap();
    assert!(text.find("\"status\"").unwrap() < text.find("\"data\"").unwrap());
    assert!(text.find("\"height\"").unwrap() < text.find("\"hash\"").unwrap());
    assert!(out.stderr.is_empty());
}

#[test]
fn json_env_var_turns_on_json() {
    let m = mock(vec![ok(json!({ "hash": HASH }))]);
    let out = sochain(&m, &config())
        .env("SOCHAIN_JSON", "1")
        .args(["best-block-hash", "DOGE"])
        .output()
        .unwrap();
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["data"]["hash"], HASH);
}

#[test]
fn user_input_cannot_escape_the_api_path() {
    let m = mock(vec![fail(404, "Unable to fetch block data.")]);
    sochain(&m, &config())
        .args(["block", "BTC", "../../x?y=1"])
        .assert()
        .code(3);
    let paths = m.paths();
    assert!(paths[0].starts_with("/api/v3/block/BTC/"), "{paths:?}");
    assert!(!paths[0].contains('?'), "{paths:?}");
}

#[test]
fn not_found_exits_3() {
    let m = mock(vec![fail(404, "Transaction data not found.")]);
    sochain(&m, &config())
        .args(["transaction", "BTC", TXID])
        .assert()
        .code(3)
        .stdout("")
        .stderr("sochain: Transaction data not found.\n");
}

#[test]
fn errors_are_json_on_stderr_with_json() {
    let m = mock(vec![fail(400, "Bad direction.")]);
    let out = sochain(&m, &config())
        .args(["transactions", "BTC", ADDR, "--direction", "in", "--json"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    assert!(out.stdout.is_empty());
    let v: Value = serde_json::from_slice(&out.stderr).unwrap();
    assert_eq!(
        v,
        json!({ "status": "fail", "data": { "error_message": "Bad direction.", "code": "BAD_INPUT" } })
    );
}

#[test]
fn unauthorized_exits_6_and_suggests_a_key() {
    let m = mock(vec![fail(401, "API Key invalid.")]);
    sochain(&m, &config())
        .args(["balance", "BTC", ADDR])
        .assert()
        .code(6)
        .stderr(predicate::str::contains("API Key invalid."))
        .stderr(predicate::str::contains("sochain auth login"));
}

#[test]
fn unavailable_exits_4() {
    let m = mock(vec![fail(503, "Briefly unavailable.")]);
    sochain(&m, &config())
        .args(["network-info", "BTC"])
        .assert()
        .code(4)
        .stderr("sochain: Briefly unavailable.\n");

    let mut page = reply(502, json!(null));
    page.content_type = "text/html";
    page.body = "<html>bad gateway</html>".into();
    let m = mock(vec![page]);
    sochain(&m, &config())
        .args(["network-info", "BTC"])
        .assert()
        .code(4)
        .stderr(predicate::str::contains("unavailable right now (HTTP 502)"));
}

#[test]
fn short_rate_limits_are_waited_out() {
    let busy = with_header(fail(429, "Too many requests."), "retry-after", "1");
    let m = mock(vec![busy, ok(json!({ "hash": HASH }))]);
    sochain(&m, &config())
        .args(["best-block-hash", "BTC"])
        .assert()
        .success()
        .stdout(format!("{HASH}\n"))
        .stderr(predicate::str::contains("retrying in 1 second"));
    assert_eq!(m.paths().len(), 2);
}

#[test]
fn long_rate_limits_exit_5_at_once() {
    let limited = with_header(fail(429, "Daily limit reached."), "retry-after", "3600");
    let m = mock(vec![limited]);
    let out = sochain(&m, &config())
        .args(["best-block-hash", "BTC", "--json"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(5));
    let v: Value = serde_json::from_slice(&out.stderr).unwrap();
    assert_eq!(v["data"]["code"], "RATE_LIMITED");
    assert_eq!(v["data"]["retry_after_secs"], 3600);
    assert!(
        v["data"]["error_message"]
            .as_str()
            .unwrap()
            .contains("Daily limit reached")
    );
    assert_eq!(m.paths().len(), 1);
}

#[test]
fn secrets_are_refused_without_a_request() {
    let m = mock(vec![]);
    sochain(&m, &config())
        .args([
            "balance",
            "BTC",
            "KwDiBf89QgGbjEhKnhXJuH7LrciVrZi3qYjgd9M7rFU73sVHnoWn",
        ])
        .assert()
        .code(2)
        .stderr(predicate::str::contains("looks like a private key"));
    assert!(m.paths().is_empty());
}

#[test]
fn the_key_is_sent_in_the_api_key_header() {
    let m = mock(vec![ok(json!({ "hash": HASH }))]);
    sochain(&m, &config())
        .env("SOCHAIN_API_KEY", KEY)
        .args(["best-block-hash", "BTC"])
        .assert()
        .success();
    let r = m.request(0);
    assert_eq!(r.header("api-key"), Some(KEY));
    let agent = r.header("user-agent").unwrap();
    assert!(agent.starts_with("sochain-cli/"), "{agent}");
}

#[test]
fn no_key_header_without_a_key() {
    let m = mock(vec![ok(json!({ "hash": HASH }))]);
    sochain(&m, &config())
        .args(["best-block-hash", "BTC"])
        .assert()
        .success();
    assert_eq!(m.request(0).header("api-key"), None);
}

fn account() -> Value {
    json!({
        "last_login_at": 1_790_000_000,
        "plan": { "name": "free", "max_daily_requests": 2500,
                  "current_period_ends_at": null, "will_renew_at_period_end": false },
        "num_requests_used": { "today": 12, "yesterday": 3400 },
        "key": { "name": "laptop", "access": "read_only" }
    })
}

#[test]
fn login_checks_and_saves_the_key_then_lookups_use_it() {
    let dir = config();
    let m = mock(vec![reply(200, account()), ok(json!({ "hash": HASH }))]);
    sochain(&m, &dir)
        .args(["auth", "login"])
        .write_stdin(format!("{KEY}\n"))
        .assert()
        .success()
        .stdout(predicate::str::contains(
            "Logged in with the key \"laptop\" (free plan).",
        ))
        .stdout(predicate::str::contains(KEY).not());
    assert_eq!(m.request(0).path, "/api/v3/account_info");
    assert_eq!(m.request(0).header("api-key"), Some(KEY));

    let file = dir.path().join("credentials.json");
    let saved: Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
    assert_eq!(saved["api_key"], KEY);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&file).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
    }

    sochain(&m, &dir)
        .args(["best-block-hash", "BTC"])
        .assert()
        .success();
    assert_eq!(m.request(1).header("api-key"), Some(KEY));

    let m = mock(vec![]);
    sochain(&m, &dir)
        .args(["auth", "logout"])
        .assert()
        .success()
        .stdout(predicate::str::contains("Removed the saved key"));
    assert!(!file.exists());
}

#[test]
fn login_does_not_save_a_rejected_key() {
    let dir = config();
    let m = mock(vec![fail(401, "API Key invalid.")]);
    sochain(&m, &dir)
        .args(["auth", "login"])
        .write_stdin("nope-nope\n")
        .assert()
        .code(6);
    assert!(!dir.path().join("credentials.json").exists());
}

#[test]
fn login_rejects_malformed_keys() {
    let dir = config();
    let m = mock(vec![]);
    sochain(&m, &dir)
        .args(["auth", "login", "--no-verify"])
        .write_stdin("two words\n")
        .assert()
        .code(2);
    assert!(m.paths().is_empty());
    assert!(!dir.path().join("credentials.json").exists());
}

#[test]
fn account_needs_a_key() {
    let m = mock(vec![]);
    sochain(&m, &config())
        .arg("account")
        .assert()
        .code(6)
        .stderr(predicate::str::contains("needs an API key"));
    assert!(m.paths().is_empty());
}

#[test]
fn account_prints_usage_and_json_without_envelope() {
    let m = mock(vec![reply(200, account()), reply(200, account())]);
    sochain(&m, &config())
        .env("SOCHAIN_API_KEY", KEY)
        .arg("account")
        .assert()
        .success()
        .stdout(predicate::str::contains("Plan free"))
        .stdout(predicate::str::contains(
            "Requests today 12 · yesterday 3,400",
        ))
        .stdout(predicate::str::contains("Key \"laptop\" (read-only)"));
    let out = sochain(&m, &config())
        .env("SOCHAIN_API_KEY", KEY)
        .args(["account", "--json"])
        .output()
        .unwrap();
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v, account());
}

#[test]
fn address_history_pages_by_number() {
    let rows: Vec<Value> = (0..10).map(|_| history_row("0.50000000")).collect();
    let m = mock(vec![ok(json!({ "transactions": rows }))]);
    sochain(&m, &config())
        .args(["transactions", "BTC", ADDR, "--page", "2"])
        .assert()
        .success()
        .stdout(predicate::str::contains("+0.5 BTC ($40,000)"))
        .stdout(predicate::str::contains(TXID))
        .stdout(predicate::str::contains(format!(
            "More: sochain transactions BTC {ADDR} --page 3"
        )));
    assert_eq!(m.paths(), [format!("/api/v3/transactions/BTC/{ADDR}/2")]);
}

#[test]
fn filtered_history_sends_the_filters_and_prints_the_cursor() {
    let m = mock(vec![ok(json!({
        "transactions": [history_row("-0.25000000")],
        "next_cursor": "abc123", "page_size": 1, "from_height": 0, "to_height": null,
        "direction": "out", "unconfirmed": "include", "tip_height": 970000
    }))]);
    sochain(&m, &config())
        .args([
            "transactions",
            "BTC",
            ADDR,
            "--from-time",
            "2025-01-01",
            "--direction",
            "out",
            "--page-size",
            "1",
            "--currency",
            "eur",
        ])
        .assert()
        .success()
        .stdout(predicate::str::contains("-0.25 BTC"))
        .stdout(predicate::str::contains(format!(
            "More: sochain transactions BTC {ADDR} --cursor abc123"
        )));
    let path = &m.paths()[0];
    assert!(
        path.starts_with(&format!("/api/v3/transactions/BTC/{ADDR}?")),
        "{path}"
    );
    for part in [
        "currency=EUR",
        "from_time=2025-01-01",
        "direction=out",
        "page_size=1",
    ] {
        assert!(path.contains(part), "{path} lacks {part}");
    }
}

#[test]
fn csv_history_goes_to_stdout_and_the_cursor_to_stderr() {
    let csv = "time_utc,block,txid\n2026-09-28T12:34:10Z,968995,abc\n";
    let mut r = with_header(reply(200, json!(null)), "x-next-cursor", "next1");
    r.content_type = "text/csv";
    r.body = csv.into();
    let m = mock(vec![r]);
    sochain(&m, &config())
        .args(["transactions", "BTC", ADDR, "--from-height", "1", "--csv"])
        .assert()
        .success()
        .stdout(csv)
        .stderr(predicate::str::contains("--csv --cursor next1"));
    let seen = m.request(0);
    assert!(seen.path.contains("format=csv"), "{}", seen.path);
    assert_eq!(seen.header("accept"), Some("text/csv"));
}

#[test]
fn page_and_filters_do_not_mix() {
    let m = mock(vec![]);
    sochain(&m, &config())
        .args([
            "transactions",
            "BTC",
            ADDR,
            "--page",
            "2",
            "--direction",
            "in",
        ])
        .assert()
        .code(2);
    assert!(m.paths().is_empty());
}

#[test]
fn transaction_text_names_inputs_outputs_and_fee() {
    let m = mock(vec![ok(transaction())]);
    sochain(&m, &config())
        .args(["tx", "BTC", TXID, "--currency", "USD"])
        .assert()
        .success()
        .stdout(predicate::str::contains(format!(
            "Transaction {TXID} on Bitcoin"
        )))
        .stdout(predicate::str::contains(
            "Status waiting in the mempool (unconfirmed)",
        ))
        .stdout(predicate::str::contains(format!(
            "  {OTHER}  0.00112405 BTC"
        )))
        .stdout(predicate::str::contains("  data (OP_RETURN)  0 BTC"))
        .stdout(predicate::str::contains(
            "Fee 0.0000068 BTC ($0.54) · 470 bytes, 308 vbytes",
        ));
    assert_eq!(
        m.paths(),
        [format!("/api/v3/transaction/BTC/{TXID}?currency=USD")]
    );
}

#[test]
fn transaction_status_explains_replacements() {
    let m = mock(vec![ok(json!({
        "network": "BTC", "hash": TXID, "status": "replaced", "block_height": null,
        "confirmations": null, "replaced_by": HASH, "replaced_by_status": "mined",
        "replaced_by_height": 970001, "replaced_ancestor": null, "removed_at": 1_790_000_000
    }))]);
    sochain(&m, &config())
        .args(["status", "BTC", TXID])
        .assert()
        .success()
        .stdout(predicate::str::contains(format!(
            "Replaced: another transaction spends one of its inputs (a fee bump or double spend): {HASH}, mined in block 970,001."
        )));
}

#[test]
fn price_at_a_date_uses_its_unix_time() {
    let m = mock(vec![ok(
        json!({ "value": "42000.00000000", "currency": "USD" }),
    )]);
    sochain(&m, &config())
        .args(["price", "BTC", "--time", "2024-01-01"])
        .assert()
        .success()
        .stdout("1 BTC = $42,000.00 (that UTC day's opening price)\n");
    assert_eq!(m.paths(), ["/api/v3/price/BTC/1704067200"]);
}

fn network_info() -> Value {
    json!({
        "block_count": 970710, "best_block_hash": HASH, "hashrate": "925644484990023500000",
        "mempool": { "mempool_txs": 56010, "mempool_size": 35987720, "updated_at": 1_791_599_830,
            "blocks": [
                { "block_num": 1, "min_fee_rate": 1, "max_fee_rate": 140, "median_fee_rate": 1,
                  "min_fee_rate_possible": 1, "weight": 3990487, "size": 1578709, "num_txs": 4080,
                  "min_fee_rate_precise": "0.10", "max_fee_rate_precise": "140.00",
                  "median_fee_rate_precise": "0.28", "min_fee_rate_possible_precise": "0.10" }
            ] }
    })
}

#[test]
fn fees_show_the_suggested_rate() {
    let m = mock(vec![ok(network_info()), ok(network_info())]);
    sochain(&m, &config())
        .args(["fees", "BTC"])
        .assert()
        .success()
        .stdout(predicate::str::contains(
            "Suggested fee rate 1 sat/vB (the next block's median, rounded up).",
        ));
    let out = sochain(&m, &config())
        .args(["fees", "BTC", "--json"])
        .output()
        .unwrap();
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["data"]["unit"], "sat/vB");
    assert_eq!(v["data"]["suggested_fee_rate"], 1);
    assert_eq!(m.paths(), ["/api/v3/network_info/BTC"; 2]);
}

#[test]
fn warning_headers_are_noted_in_text_mode_only() {
    let behind = || {
        with_header(
            ok(json!({ "hash": HASH })),
            "warning",
            r#"199 - "data is 2 blocks behind""#,
        )
    };
    let m = mock(vec![behind(), behind()]);
    sochain(&m, &config())
        .args(["best-block-hash", "BTC"])
        .assert()
        .success()
        .stderr("sochain: note from SoChain: data is 2 blocks behind\n");
    sochain(&m, &config())
        .args(["best-block-hash", "BTC", "--json"])
        .assert()
        .success()
        .stderr("");
}

#[test]
fn text_from_the_api_cannot_drive_the_terminal() {
    let m = mock(vec![fail(404, "no \u{1b}[31msuch\u{7} block")]);
    sochain(&m, &config())
        .args(["block", "BTC", "1"])
        .assert()
        .code(3)
        .stderr("sochain: no [31msuch block\n");
}

#[test]
fn chart_text_shows_the_latest_points() {
    let points: Vec<Value> = (0..40)
        .map(|i| json!({ "t": 1_790_000_000 + i * 86_400, "v": 1000 + i }))
        .collect();
    let m = mock(vec![ok(
        json!({ "series": "tx_count", "interval": "day", "points": points }),
    )]);
    sochain(&m, &config())
        .args([
            "chart",
            "DOGE",
            "tx_count",
            "--last",
            "2",
            "--from",
            "1790000000",
        ])
        .assert()
        .success()
        .stdout(predicate::str::contains(
            "DOGE tx_count by day, last 2 of 40 points",
        ))
        .stdout(predicate::str::contains("1,039"));
    assert_eq!(
        m.paths(),
        ["/api/v3/charts/DOGE/tx_count/day?from=1790000000"]
    );
}

#[test]
fn skill_install_verifies_the_digest_and_sends_no_key() {
    let skill = "---\nname: sochain-blockchain-data\ndescription: x\n---\n# SoChain\n";
    let digest = {
        use sha2::{Digest, Sha256};
        let h = Sha256::digest(skill.as_bytes());
        format!(
            "sha256:{}",
            h.iter().map(|b| format!("{b:02x}")).collect::<String>()
        )
    };
    let index = json!({ "skills": [{
        "name": "sochain-blockchain-data", "type": "skill-md",
        "url": "/.well-known/agent-skills/sochain-blockchain-data/SKILL.md", "digest": digest
    }] });
    let mut md = reply(200, json!(null));
    md.content_type = "text/markdown";
    md.body = skill.into();
    let m = mock(vec![reply(200, index), md]);
    let dir = tempfile::tempdir().unwrap();
    sochain(&m, &config())
        .env("SOCHAIN_API_KEY", KEY)
        .args(["skill", "install", "--dir"])
        .arg(dir.path())
        .assert()
        .success()
        .stdout(predicate::str::contains("installed"));
    let installed = dir.path().join("sochain-blockchain-data").join("SKILL.md");
    assert_eq!(std::fs::read_to_string(installed).unwrap(), skill);
    for i in 0..2 {
        assert_eq!(m.request(i).header("api-key"), None);
    }
}

#[test]
fn skill_install_refuses_a_mismatched_digest() {
    let index = json!({ "skills": [{
        "name": "sochain-blockchain-data", "type": "skill-md",
        "url": "/skill.md", "digest": "sha256:00"
    }] });
    let mut md = reply(200, json!(null));
    md.body = "---\nname: sochain-blockchain-data\n---\n".into();
    let m = mock(vec![reply(200, index), md]);
    let dir = tempfile::tempdir().unwrap();
    sochain(&m, &config())
        .args(["skill", "install", "--dir"])
        .arg(dir.path())
        .assert()
        .code(1)
        .stderr(predicate::str::contains(
            "does not match its published digest",
        ));
    assert!(!dir.path().join("sochain-blockchain-data").exists());
}

#[test]
fn schema_and_guide_need_no_network() {
    let m = mock(vec![]);
    let out = sochain(&m, &config()).arg("schema").output().unwrap();
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["name"], "sochain");
    assert!(v["commands"].as_object().unwrap().len() > 20);
    sochain(&m, &config())
        .arg("guide")
        .assert()
        .success()
        .stdout(predicate::str::contains("Using `sochain` from scripts"));
    assert!(m.paths().is_empty());
}

#[test]
fn help_and_version_exit_0() {
    let m = mock(vec![]);
    sochain(&m, &config()).arg("--help").assert().success();
    sochain(&m, &config())
        .arg("--version")
        .assert()
        .success()
        .stdout(predicate::str::starts_with("sochain "));
}

#[test]
fn skill_files_must_be_on_the_same_site() {
    let index = json!({ "skills": [{
        "name": "sochain-blockchain-data", "type": "skill-md",
        "url": "https://example.com/SKILL.md", "digest": "sha256:00"
    }] });
    let m = mock(vec![reply(200, index)]);
    sochain(&m, &config())
        .args(["skill", "install", "--print"])
        .assert()
        .code(1)
        .stderr(predicate::str::contains("not on sochain.com"));
    assert_eq!(m.paths().len(), 1);
}

#[test]
fn chart_sends_currency_only_for_price_usd() {
    let chart = |series: &str| ok(json!({ "series": series, "interval": "day", "points": [] }));
    let m = mock(vec![chart("tx_count"), chart("price_usd")]);
    for series in ["tx_count", "price_usd"] {
        sochain(&m, &config())
            .args(["chart", "BTC", series, "--currency", "EUR"])
            .assert()
            .success();
    }
    assert_eq!(
        m.paths(),
        [
            "/api/v3/charts/BTC/tx_count/day",
            "/api/v3/charts/BTC/price_usd/day?currency=EUR"
        ]
    );
}

#[test]
fn orphaned_blocks_say_so() {
    let mut b = block();
    b["confirmations"] = json!(-1);
    let m = mock(vec![ok(b)]);
    sochain(&m, &config())
        .args(["block", "BTC", "968995"])
        .assert()
        .success()
        .stdout(predicate::str::contains("Orphaned: this block is not part"))
        .stdout(predicate::str::contains("Confirmations").not());
}

#[test]
fn litecoin_blocks_leave_the_mweb_pool_out_of_moved() {
    let mut b = block();
    b["value_out"] = json!("465500.00000000");
    b["mweb"] = json!({ "pool": "465488.20543425", "pool_change": "0.00000000",
        "pegin": "0.00000000", "pegin_count": 0, "pegout": "0.00000000",
        "pegout_count": 0, "fees": "0.00000000", "kernels": 0 });
    let m = mock(vec![ok(b)]);
    sochain(&m, &config())
        .args(["block", "LTC", "3192467"])
        .assert()
        .success()
        .stdout(predicate::str::contains("11.79 LTC moved"))
        .stdout(predicate::str::contains("MWEB pool 465,488.21 LTC"));
}

#[test]
fn inputs_without_an_address_are_told_apart() {
    let mut tx = transaction();
    let input = |address: Value, previous: Value, mweb: Option<&str>| {
        let mut i = json!({ "index": 0, "value": "1.00000000", "address": address,
            "scriptSig": { "hex": "", "asm": "" }, "witness": [], "previous_output": previous });
        if let Some(m) = mweb {
            i["mweb"] = json!(m);
        }
        i
    };
    tx["inputs"] = json!([
        input(Value::Null, Value::Null, None),
        input(Value::Null, json!({ "hash": TXID, "index": 0 }), None),
        input(
            Value::Null,
            json!({ "hash": TXID, "index": 1 }),
            Some("pool")
        ),
        input(
            Value::Null,
            json!({ "hash": TXID, "index": 2 }),
            Some("pegin")
        ),
    ]);
    let m = mock(vec![ok(tx)]);
    sochain(&m, &config())
        .args(["tx", "LTC", TXID])
        .assert()
        .success()
        .stdout(predicate::str::contains("  newly mined coins  1 LTC"))
        .stdout(predicate::str::contains("  (no address)  1 LTC"))
        .stdout(predicate::str::contains("  MWEB pool  1 LTC"))
        .stdout(predicate::str::contains("  MWEB peg-in  1 LTC"));
}

#[test]
fn hashes_are_sent_in_lower_case() {
    let m = mock(vec![ok(transaction())]);
    sochain(&m, &config())
        .args(["tx", "BTC", &TXID.to_ascii_uppercase()])
        .assert()
        .success();
    assert_eq!(m.paths(), [format!("/api/v3/transaction/BTC/{TXID}")]);
}

#[test]
fn price_time_must_be_seconds() {
    let m = mock(vec![]);
    for bad in ["1704067200000", "0"] {
        sochain(&m, &config())
            .args(["price", "BTC", "--time", bad])
            .assert()
            .code(2)
            .stderr(predicate::str::contains("7 to 10 digits"));
    }
    assert!(m.paths().is_empty());
}

#[test]
fn balance_before_the_first_block_is_not_todays() {
    let m = mock(vec![ok(json!({
        "address": ADDR, "height": null, "time": null, "block_hash": null,
        "confirmed": "0.00000000", "tip_height": 970712
    }))]);
    sochain(&m, &config())
        .args(["balance", "BTC", ADDR, "--time", "2008-01-01"])
        .assert()
        .success()
        .stdout(format!(
            "{ADDR} held nothing then: that is before Bitcoin's first block\n"
        ));
}

#[test]
fn next_page_hints_keep_page_size_and_currency() {
    let m = mock(vec![ok(
        json!({ "transactions": [history_row("1.00000000")], "next_cursor": "c2" }),
    )]);
    sochain(&m, &config())
        .args(["txs", "BTC", ADDR, "--page-size", "1", "--currency", "EUR"])
        .assert()
        .success()
        .stdout(predicate::str::contains(format!(
            "More: sochain transactions BTC {ADDR} --cursor c2 --page-size 1 --currency EUR"
        )));
}

#[test]
fn short_busy_replies_are_retried() {
    let busy = with_header(fail(503, "Busy, try again."), "retry-after", "1");
    let m = mock(vec![busy, ok(json!({ "hash": HASH }))]);
    sochain(&m, &config())
        .args(["best-block-hash", "BTC"])
        .assert()
        .success()
        .stderr(predicate::str::contains(
            "SoChain is busy; retrying in 1 second",
        ));
    assert_eq!(m.paths().len(), 2);
}

#[test]
fn rich_list_pages_stop_at_the_top_1000() {
    let m = mock(vec![]);
    sochain(&m, &config())
        .args(["rich-list", "BTC", "--page", "11"])
        .assert()
        .code(2)
        .stderr(predicate::str::contains("--page is at most 10"));
    assert!(m.paths().is_empty());
}

#[test]
fn transaction_kind_is_shown_with_its_certainty() {
    let mut tx = transaction();
    tx["kind"] = json!("coinjoin");
    tx["heuristic"] = json!(true);
    let mut plain = transaction();
    plain["kind"] = json!("batch_payout");
    plain["heuristic"] = json!(false);
    let m = mock(vec![ok(tx), ok(plain), ok(transaction())]);
    sochain(&m, &config())
        .args(["tx", "BTC", TXID])
        .assert()
        .success()
        .stdout(predicate::str::contains("Kind CoinJoin (likely)\n"));
    sochain(&m, &config())
        .args(["tx", "BTC", TXID])
        .assert()
        .success()
        .stdout(predicate::str::contains("Kind batch payout\n"));
    sochain(&m, &config())
        .args(["tx", "BTC", TXID])
        .assert()
        .success()
        .stdout(predicate::str::contains("Kind").not());
}

#[test]
fn a_loading_mempool_is_noted() {
    let mut info = network_info();
    info["mempool"]["loading"] = json!(true);
    let m = mock(vec![ok(info.clone()), ok(info), ok(network_info())]);
    for cmd in ["network-info", "fees"] {
        sochain(&m, &config())
            .args([cmd, "BTC"])
            .assert()
            .success()
            .stdout(predicate::str::contains("still reading the mempool in"));
    }
    sochain(&m, &config())
        .args(["fees", "BTC"])
        .assert()
        .success()
        .stdout(predicate::str::contains("still reading").not());
}

#[test]
fn account_shows_the_monthly_quota() {
    let mut a = account();
    a["plan"]["name"] = json!("hobby");
    a["plan"]["max_monthly_requests"] = json!(500000);
    a["num_requests_used"]["this_month"] = json!(12345);
    a["quota_resets_in_seconds"] = json!(273_600);
    let m = mock(vec![reply(200, a)]);
    sochain(&m, &config())
        .env("SOCHAIN_API_KEY", KEY)
        .arg("account")
        .assert()
        .success()
        .stdout(predicate::str::contains("Plan hobby"))
        .stdout(predicate::str::contains(
            "Requests this month 12,345 of 500,000 · resets in 3 days 4 h",
        ));
}

#[test]
fn price_in_another_currency_is_just_the_price() {
    let m = mock(vec![ok(
        json!({ "value": "70000.00000000", "currency": "EUR", "as_of": 1_790_000_000 }),
    )]);
    sochain(&m, &config())
        .args(["price", "BTC", "--currency", "EUR"])
        .assert()
        .success()
        .stdout("1 BTC = 70,000.00 EUR as of 2026-09-21 14:13:20 UTC\n");
    assert_eq!(m.paths(), ["/api/v3/price/BTC?currency=EUR"]);
}

#[test]
fn key_exposure_text_says_whether_the_key_is_exposed() {
    let addr = "bc1pxwww0ct9ue7e8tdnlmug5m2tamfn7q06sahstg39ys4c9f3340qqxrdu9k";
    let m = mock(vec![ok(json!({
        "network": "BTC",
        "address": addr,
        "status": "exposed_taproot",
        "exposed": true,
        "has_balance": true,
        "post_quantum": false,
        "label": "Key exposed (Taproot)",
        "script_type": "Taproot (P2TR)",
        "summary": "Taproot puts the public key on-chain.",
        "balance": "0.50000000",
        "txs_received": 3,
        "txs_sent": 1
    }))]);
    sochain(&m, &config())
        .args(["exposure", "btc", addr])
        .assert()
        .success()
        .stdout(predicate::str::contains(
            "Key exposed (Taproot): public key exposed on-chain",
        ))
        .stdout(predicate::str::contains(
            "Balance: 0.5 BTC (3 transactions received, 1 sent)",
        ));
    assert_eq!(m.paths(), [format!("/api/v3/key_exposure/BTC/{addr}")]);
}

#[test]
fn key_exposure_handles_private_addresses() {
    let addr = "zs1z7rejlpsa98s2rrrfkwmaxu53e4ue0ulcrw0h4x5g8jl04tak0d3mm47vdtahatqrlkngh9sly";
    let m = mock(vec![ok(json!({
        "network": "ZEC",
        "address": addr,
        "status": "shielded_zcash",
        "exposed": false,
        "has_balance": null,
        "post_quantum": false,
        "label": "Shielded",
        "script_type": "Sapling",
        "summary": "Shielded addresses keep keys off the transparent chain.",
        "balance": null,
        "txs_received": null,
        "txs_sent": null
    }))]);
    sochain(&m, &config())
        .args(["key-exposure", "ZEC", addr])
        .assert()
        .success()
        .stdout(predicate::str::contains("Shielded: public key not exposed"))
        .stdout(predicate::str::contains("Balance: not visible on-chain"));
}

/// Exercise both renderers against the same response, including extra fields.
fn operation(
    args: &[&str],
    method: &str,
    path: &str,
    body: Option<Value>,
    mut data: Value,
    expected: &str,
) {
    data["future_field"] = json!({"optional":null});
    let m = mock(vec![ok(data.clone()), ok(data.clone())]);
    let cfg = config();
    for i in 0..2 {
        let mut command = sochain(&m, &cfg);
        command.env("SOCHAIN_API_KEY", KEY).args(args);
        if i == 1 {
            command.arg("--json");
        }
        let result = command.assert().success().stderr("");
        let stdout = std::str::from_utf8(&result.get_output().stdout).unwrap();
        if i == 1 {
            assert_eq!(
                serde_json::from_str::<Value>(stdout).unwrap(),
                json!({"status":"success","data":data})
            );
        } else {
            assert!(stdout.contains(expected), "{args:?}: {stdout}");
            assert!(!stdout.contains(KEY));
            let count = usize::from(args.starts_with(&["webhooks", "create"]));
            assert_eq!(
                stdout.matches("signing-value").count(),
                count,
                "{args:?}: {stdout}"
            );
        }
        let seen = m.request(i);
        assert_eq!(seen.method, method);
        assert_eq!(seen.path, format!("/api/v3/{path}"));
        assert_eq!(seen.header("api-key"), Some(KEY));
        assert_eq!(seen.header("accept"), Some("application/json"));
        assert_eq!(
            seen.header("content-type"),
            body.as_ref().map(|_| "application/json")
        );
        assert_eq!(seen.body, body);
    }
}

#[test]
fn analytics_live_shapes_and_queries() {
    operation(
        &["analytics", "overview", "btc"],
        "GET",
        "analytics/BTC/overview",
        None,
        json!({"sync":{"computed_height":982279},"kpis":[{"name":"Exposed supply","value":10}],"catalog":{"total_metrics":85},"producers":{"items":[{"name":"Sample pool"}]},"signals":{"active_count":0,"items":[]},"anomalies":[]}),
        "Exposed supply",
    );
    operation(
        &[
            "analytics",
            "series",
            "btc",
            "--metrics",
            "mvrv,sopr",
            "--index",
            "day1",
            "--from",
            "1970-01-01T02:00:00+02:00",
            "--to",
            "1970-01-02",
        ],
        "GET",
        "analytics/BTC/series?metrics=mvrv%2Csopr&index=day1&from=0&to=172799",
        None,
        json!({"timestamps":[0,86400],"heights":[1,2],"series":{"mvrv":{"unit":"ratio","aggregation":"last","values":[0.97,null]},"sopr":{"values":[null,1.25]}}}),
        "1970-01-02 00:00:00 UTC\t2\t—\t1.25",
    );
    operation(
        &[
            "analytics",
            "series",
            "ltc",
            "--index",
            "hour1",
            "--last",
            "2",
            "--to",
            "90000",
        ],
        "GET",
        "analytics/LTC/series?index=hour1&from=86400&to=90000",
        None,
        json!({"series":{"price_usd":{"values":[]}}}),
        "price_usd",
    );
    operation(
        &[
            "analytics",
            "anomalies",
            "DOGE",
            "--window",
            "7d",
            "--limit",
            "2",
        ],
        "GET",
        "analytics/DOGE/anomalies?window=7d&limit=2",
        None,
        json!({"anomalies":[{"series":"segwit_adoption_pct","window":"7d","z_score":-8.1}]}),
        "segwit_adoption_pct",
    );
    operation(
        &[
            "analytics",
            "signals",
            "zec",
            "--clock",
            "tip",
            "--family",
            "mining",
            "--state",
            "all",
            "--limit",
            "30",
        ],
        "GET",
        "analytics/ZEC/signals?clock=tip&family=mining&state=all&limit=30",
        None,
        json!({"rows":[{"id":"producer_top_share_bounds","state":null,"bounds":["0.258451","0.263905"]}]}),
        "0.258451, 0.263905",
    );
}

#[test]
fn analytics_and_bucket_csv_are_verbatim() {
    let csv = "a,b\r\n1,2\r\n";
    for endpoint in ["overview", "anomalies", "series", "signals", "transactions"] {
        let bucket = endpoint == "transactions";
        let (group, id, path) = if bucket {
            ("buckets", "cold", "buckets/cold")
        } else {
            ("analytics", "BTC", "analytics/BTC")
        };
        let m = mock(vec![Reply {
            status: 200,
            headers: vec![],
            content_type: "text/csv",
            body: csv.into(),
        }]);
        sochain(&m, &config())
            .env("SOCHAIN_API_KEY", KEY)
            .args([group, endpoint, id, "--csv"])
            .assert()
            .success()
            .stdout(csv);
        assert_eq!(m.request(0).header("accept"), Some("text/csv"));
        assert_eq!(m.paths(), [format!("/api/v3/{path}/{endpoint}?format=csv")]);
    }
}

#[test]
fn csv_json_errors_and_keyless_forbidden_are_preserved() {
    let message = "Keyless analytics history is limited. Send a free API KEY for 1 year.";
    for (status, exit) in [(403, 6), (400, 2), (503, 4)] {
        let m = mock(vec![fail(status, message)]);
        let result = sochain(&m, &config())
            .args(["analytics", "series", "BTC", "--csv", "--json"])
            .assert()
            .code(exit)
            .stdout("");
        let error: Value = serde_json::from_slice(&result.get_output().stderr).unwrap();
        assert_eq!(error["data"]["error_message"], message);
    }
}

#[test]
fn public_reports_and_batch() {
    operation(
        &["safety", "btc", ADDR, "--sender", OTHER],
        "GET",
        &format!("address_safety/BTC/{ADDR}?sender={OTHER}"),
        None,
        json!({"network":"BTC","address":ADDR,"verdict":"caution","warnings":[{"title":"Visible public key"}]}),
        "Visible public key",
    );
    operation(
        &["risk", "btctest", TXID],
        "GET",
        &format!("transaction_risk/BTCTEST/{TXID}"),
        None,
        json!({"txid":TXID,"status":"pending","risk_level":"medium","factors":[{"title":"Pending"}]}),
        TXID,
    );
    operation(
        &["hygiene", "btc", ADDR, "--limit", "5"],
        "GET",
        &format!("utxo_hygiene/BTC/{ADDR}?limit=5"),
        None,
        json!({"summary":{"utxos_scanned":5},"flagged_utxos":[{"txid":TXID,"classification":"uneconomical_dust"}]}),
        "uneconomical_dust",
    );
    operation(
        &["quantum", "ltc"],
        "GET",
        "quantum_exposure/LTC",
        None,
        json!({"supply":{"exposed":"42.00000000"}}),
        "42.00000000",
    );
    operation(
        &[
            "pq",
            "ltctest",
            "--filter",
            "verified",
            "--scheme",
            "s",
            "--status",
            "verified",
            "--unspent",
            "--page",
            "2",
            "--limit",
            "3",
        ],
        "GET",
        "pq/LTCTEST/transactions?filter=verified&scheme=s&status=verified&unspent=true&page=2&limit=3",
        None,
        json!({"total_txs":4,"transactions":[{"txid":TXID,"scheme":"s"}]}),
        TXID,
    );
    operation(
        &["exposure-batch", "auto", "--prefer", "ltc", ADDR, OTHER],
        "POST",
        "key_exposure/batch",
        Some(json!({"network":"AUTO","prefer":"LTC","addresses":[ADDR,OTHER]})),
        json!({"summary":{"checked":1},"results":[{"address":ADDR,"balance":null},{"address":OTHER,"error":"invalid"}]}),
        OTHER,
    );
    operation(
        &["exposure", "auto", ADDR, "--prefer", "btc"],
        "GET",
        &format!("key_exposure/AUTO/{ADDR}?prefer=BTC"),
        None,
        json!({"address":ADDR,"network":"BTC","label":"Hidden","script_type":"P2PKH","summary":"Unused","exposed":false,"balance":"0.10000000"}),
        "0.1 BTC",
    );
}

#[test]
fn bucket_routes() {
    let info = json!({"bucket":"fund","network":"BTC","num_addresses":1,"version":3});
    operation(
        &["buckets", "list"],
        "GET",
        "buckets",
        None,
        json!({"buckets":[info]}),
        "fund",
    );
    operation(
        &["buckets", "get", "fund"],
        "GET",
        "buckets/fund",
        None,
        info.clone(),
        "fund",
    );
    operation(
        &["buckets", "create", "btc", "fund"],
        "POST",
        "buckets",
        Some(json!({"name":"fund","network":"BTC"})),
        info,
        "fund",
    );
    operation(
        &["buckets", "delete", "fund"],
        "DELETE",
        "buckets/fund",
        None,
        json!({"bucket":"fund","deleted":true}),
        "deleted",
    );
    operation(
        &["buckets", "add-addresses", "fund", ADDR, OTHER],
        "POST",
        "buckets/fund/addresses",
        Some(json!({"addresses":[ADDR,OTHER]})),
        json!({"added":1,"rejected":[{"address":OTHER,"reason":"invalid"}]}),
        OTHER,
    );
    operation(
        &["buckets", "remove-addresses", "fund", ADDR],
        "DELETE",
        "buckets/fund/addresses",
        Some(json!({"addresses":[ADDR]})),
        json!({"removed":1}),
        "removed",
    );
    operation(
        &[
            "buckets",
            "balance",
            "fund",
            "--time",
            "2026-04-01",
            "--members",
        ],
        "GET",
        "buckets/fund/balance?time=2026-04-01&members=true",
        None,
        json!({"confirmed":"0.12340000","members":[{"address":ADDR}]}),
        ADDR,
    );
    operation(
        &["buckets", "summary", "fund"],
        "GET",
        "buckets/fund/summary",
        None,
        json!({"txs_total":89}),
        "89",
    );
    operation(
        &["buckets", "exposure", "fund", "--limit", "300"],
        "GET",
        "buckets/fund/exposure?limit=300",
        None,
        json!({"exposed_funded":[{"address":ADDR}]}),
        ADDR,
    );
    operation(
        &["buckets", "hygiene", "fund", "--limit", "10"],
        "GET",
        "buckets/fund/utxo_hygiene?limit=10",
        None,
        json!({"verdict":"caution"}),
        "caution",
    );
    for (cmd, path, key, field, sample) in [
        ("addresses", "addresses", "addresses", "address", ADDR),
        ("utxos", "unspent_outputs", "outputs", "hash", TXID),
        ("transactions", "transactions", "transactions", "hash", TXID),
    ] {
        for page in [false, true] {
            let mut args = vec!["buckets", cmd, "fund"];
            if page {
                args.extend(["--page", "2"]);
            }
            let suffix = if page { "/2" } else { "" };
            operation(
                &args,
                "GET",
                &format!("buckets/fund/{path}{suffix}"),
                None,
                json!({(key):[{(field):sample}]}),
                sample,
            );
        }
    }
    operation(
        &[
            "buckets",
            "transactions",
            "fund",
            "--currency",
            "eur",
            "--from-height",
            "12",
            "--direction",
            "out",
            "--unconfirmed",
            "exclude",
            "--page-size",
            "3",
            "--cursor",
            "a+b",
        ],
        "GET",
        "buckets/fund/transactions?currency=EUR&from_height=12&direction=out&unconfirmed=exclude&page_size=3&cursor=a%2Bb",
        None,
        json!({"transactions":[],"next_cursor":"cursor2"}),
        "cursor2",
    );
}

#[test]
fn webhook_routes_and_secret_visibility() {
    let url = "https://example.org/events";
    let hook = json!({"id":"w1","network":"BTC","type":"address.transaction","url":url,"secret":"signing-value"});
    operation(
        &["webhooks", "list", "--limit", "20", "--cursor", "a+b"],
        "GET",
        "webhooks?limit=20&cursor=a%2Bb",
        None,
        json!({"webhooks":[hook]}),
        "w1",
    );
    operation(
        &["webhooks", "get", "w1"],
        "GET",
        "webhooks/w1",
        None,
        hook.clone(),
        url,
    );
    operation(
        &[
            "webhooks",
            "create",
            "--type",
            "address.transaction",
            "--url",
            url,
            "--network",
            "btc",
            "--addresses",
            ADDR,
            OTHER,
            "--notify-at",
            "0,1",
            "--label",
            "receipts",
        ],
        "POST",
        "webhooks",
        Some(
            json!({"type":"address.transaction","url":url,"network":"BTC","addresses":[ADDR,OTHER],"notify_at":[0,1],"label":"receipts"}),
        ),
        hook.clone(),
        "signing-value",
    );
    operation(
        &[
            "webhooks",
            "create",
            "--type",
            "address.poisoning",
            "--url",
            url,
            "--bucket",
            "fund",
        ],
        "POST",
        "webhooks",
        Some(json!({"type":"address.poisoning","url":url,"bucket":"fund"})),
        hook.clone(),
        "signing-value",
    );
    operation(
        &[
            "webhooks",
            "create",
            "--type",
            "metric.crossed",
            "--url",
            url,
            "--network",
            "BTC",
            "--rule",
            r#"{"metric":"mvrv","threshold":2}"#,
        ],
        "POST",
        "webhooks",
        Some(
            json!({"type":"metric.crossed","url":url,"network":"BTC","rule":{"metric":"mvrv","threshold":2}}),
        ),
        hook.clone(),
        "signing-value",
    );
    operation(
        &[
            "webhooks",
            "create",
            "--type",
            "transaction.confirmation",
            "--url",
            url,
            "--network",
            "BTC",
            "--transactions",
            TXID,
        ],
        "POST",
        "webhooks",
        Some(
            json!({"type":"transaction.confirmation","url":url,"network":"BTC","transactions":[TXID]}),
        ),
        hook.clone(),
        "signing-value",
    );
    operation(
        &[
            "webhooks",
            "update",
            "w1",
            "--status",
            "paused",
            "--label",
            "new",
            "--url",
            url,
            "--notify-at",
            "2,3",
        ],
        "PATCH",
        "webhooks/w1",
        Some(json!({"status":"paused","label":"new","url":url,"notify_at":[2,3]})),
        hook.clone(),
        "w1",
    );
    operation(
        &["webhooks", "update", "w1", "--threshold", "2.5"],
        "PATCH",
        "webhooks/w1",
        Some(json!({"threshold":2.5})),
        hook.clone(),
        "w1",
    );
    operation(
        &["webhooks", "verify", "w1"],
        "POST",
        "webhooks/w1/verify",
        None,
        hook,
        "w1",
    );
    operation(
        &["webhooks", "test", "w1"],
        "POST",
        "webhooks/w1/test",
        None,
        json!({"queued":true}),
        "queued",
    );
    operation(
        &["webhooks", "deliveries", "w1"],
        "GET",
        "webhooks/w1/deliveries",
        None,
        json!({"deliveries":[{"status":"sent","secret":"signing-value"}]}),
        "sent",
    );
    operation(
        &["webhooks", "delete", "w1"],
        "DELETE",
        "webhooks/w1",
        None,
        json!({"deleted":true}),
        "deleted",
    );
    operation(
        &["webhooks", "add-addresses", "w1", ADDR],
        "POST",
        "webhooks/w1/addresses",
        Some(json!({"addresses":[ADDR]})),
        json!({"added":1}),
        "added",
    );
    operation(
        &["webhooks", "remove-addresses", "w1", ADDR],
        "DELETE",
        "webhooks/w1/addresses",
        Some(json!({"addresses":[ADDR]})),
        json!({"removed":1}),
        "removed",
    );
    operation(
        &["webhooks", "add-transactions", "w1", TXID],
        "POST",
        "webhooks/w1/transactions",
        Some(json!({"transactions":[TXID]})),
        json!({"added":1}),
        "added",
    );
}

#[test]
fn validates_before_requesting_anything() {
    let m = mock(vec![ok(json!({}))]);
    let secret = "secret-extended-key-test1sample";
    for args in [
        vec!["safety", "btc", secret],
        vec!["safety", "btc", ADDR, "--sender", secret],
        vec!["risk", "btc", secret],
        vec!["hygiene", "btc", secret],
        vec!["signature-audit", "address", "btc", secret],
        vec!["sig-audit", "tx", "btc", secret],
        vec!["exposure-batch", "btc", ADDR, secret],
        vec!["exposure-batch", "auto", "-"],
        vec!["buckets", "add-addresses", "fund", ADDR, "-"],
        vec!["buckets", "remove-addresses", "fund", secret],
        vec!["webhooks", "add-addresses", "w1", ADDR, secret],
        vec!["webhooks", "remove-addresses", "w1", "-"],
        vec!["webhooks", "add-transactions", "w1", TXID, secret],
        vec![
            "webhooks",
            "create",
            "--type",
            "address.transaction",
            "--network",
            "BTC",
            "--url",
            "https://example.org",
            "--addresses",
            secret,
        ],
        vec![
            "webhooks",
            "create",
            "--type",
            "transaction.confirmation",
            "--network",
            "BTC",
            "--url",
            "https://example.org",
            "--transactions",
            "-",
        ],
    ] {
        sochain(&m, &config())
            .env("SOCHAIN_API_KEY", KEY)
            .args(args)
            .arg("--json")
            .write_stdin(format!("{ADDR}\n{secret}\n"))
            .assert()
            .code(2)
            .stdout("")
            .stderr(predicate::str::contains("private key"))
            .stderr(predicate::str::contains(secret).not());
    }
    for args in [
        vec!["analytics", "overview", "BTCTEST"],
        vec!["analytics", "anomalies", "BTC", "--limit", "51"],
        vec!["analytics", "series", "BTC", "--from", "2025-02-29"],
        vec!["analytics", "series", "BTC", "--from", "2", "--to", "1"],
        vec!["quantum", "LTCTEST"],
        vec!["webhooks", "update", "w1", "--rule", "[]"],
        vec!["webhooks", "update", "w1"],
        vec!["webhooks", "delete", ".."],
        vec!["buckets", "balance", "fund", "--members"],
        vec!["buckets", "transactions", "fund", "--page", "2", "--csv"],
        vec!["buckets", "transactions", "fund", "--page-size", "101"],
        vec!["signature-audit", "tx", "btc", "not-a-txid"],
        vec!["signature-audit", "address", "btc", ADDR, "--limit", "51"],
    ] {
        sochain(&m, &config())
            .env("SOCHAIN_API_KEY", KEY)
            .args(args)
            .assert()
            .code(2);
    }
    sochain(&m, &config())
        .args(["exposure-batch", "btc", "-"])
        .write_stdin(format!("{ADDR}\n").repeat(51))
        .assert()
        .code(2)
        .stderr(predicate::str::contains("50"));
    for args in [
        vec!["buckets", "list"],
        vec!["webhooks", "list"],
        vec!["exposure-batch", "BTC", ADDR],
        vec!["signature-audit", "address", "BTC", ADDR],
    ] {
        sochain(&m, &config())
            .args(args)
            .assert()
            .code(6)
            .stderr(predicate::str::contains("auth login"));
    }
    assert!(m.paths().is_empty());
}

fn retry(status: u16, after: &str) -> Reply {
    with_header(fail(status, "Busy."), "retry-after", after)
}

#[test]
fn only_read_operations_retry_with_separate_budgets() {
    let m = mock(vec![
        retry(503, "0"),
        retry(429, "0"),
        retry(503, "0"),
        retry(429, "0"),
        retry(429, "0"),
        ok(json!({"results":[]})),
    ]);
    sochain(&m, &config())
        .env("SOCHAIN_API_KEY", KEY)
        .args(["key-exposure-batch", "btc", "-", "--json"])
        .write_stdin(format!("{ADDR}\n\n{OTHER}\r\n"))
        .assert()
        .success()
        .stderr("");
    assert_eq!(m.paths().len(), 6);
    for i in 0..6 {
        assert_eq!(
            m.request(i).body,
            Some(json!({"network":"BTC","addresses":[ADDR,OTHER]}))
        );
    }
    for (status, code) in [(503, 4), (429, 5)] {
        for args in [
            vec!["webhooks", "test", "w1"],
            vec!["webhooks", "update", "w1", "--status", "paused"],
            vec!["buckets", "delete", "fund"],
            vec!["buckets", "create", "BTC", "fund"],
        ] {
            let m = mock(vec![retry(status, "0"), ok(json!({}))]);
            sochain(&m, &config())
                .env("SOCHAIN_API_KEY", KEY)
                .args(args)
                .assert()
                .code(code);
            assert_eq!(m.paths().len(), 1);
        }
    }
}

#[test]
fn busy_waits_are_bounded() {
    for (wait, count) in [
        ("0", 3),
        ("6", 1),
        ("garbage", 1),
        ("18446744073709551616", 1),
    ] {
        let m = mock(vec![
            retry(503, wait),
            retry(503, wait),
            retry(503, wait),
            ok(json!({})),
        ]);
        sochain(&m, &config())
            .args(["quantum", "BTC", "--json"])
            .timeout(std::time::Duration::from_secs(3))
            .assert()
            .code(4);
        assert_eq!(m.paths().len(), count);
    }
}

#[test]
fn schema_lists_reports_and_all_webhook_events() {
    let m = mock(vec![]);
    let result = sochain(&m, &config()).arg("schema").assert().success();
    let v: Value = serde_json::from_slice(&result.get_output().stdout).unwrap();
    let commands = v["commands"].as_object().unwrap();
    for (prefix, count) in [("analytics ", 4), ("buckets ", 13), ("webhooks ", 11)] {
        assert_eq!(
            commands.keys().filter(|k| k.starts_with(prefix)).count(),
            count
        );
    }
    let (_, create) = commands
        .iter()
        .find(|(k, _)| k.starts_with("webhooks create "))
        .unwrap();
    assert_eq!(create["events"].as_array().unwrap().len(), 11);
    for alias in [
        "safety",
        "risk",
        "hygiene",
        "exposure-batch",
        "quantum",
        "pq",
        "sig-audit tx",
        "sig-audit address",
        "signature-audit addr",
    ] {
        assert!(commands.values().any(|v| {
            v["aliases"]
                .as_array()
                .is_some_and(|a| a.iter().any(|item| item == alias))
        }));
    }
}

#[test]
fn redirects_only_follow_same_origin_reads() {
    let m = mock(vec![
        with_header(
            fail(307, "Moved"),
            "location",
            "/api/v3/best_block_hash/BTC",
        ),
        ok(json!({"hash":HASH})),
    ]);
    sochain(&m, &config())
        .args(["best-block-hash", "BTC"])
        .assert()
        .success();
    assert_eq!(m.paths().len(), 2);
    let m = mock(vec![
        with_header(fail(307, "Moved"), "location", "/api/v3/webhooks/w1/test"),
        ok(json!({"queued":true})),
    ]);
    sochain(&m, &config())
        .env("SOCHAIN_API_KEY", KEY)
        .args(["webhooks", "test", "w1"])
        .assert()
        .failure();
    assert_eq!(m.paths().len(), 1);
}

#[test]
fn bulk_rejects_recovery_words_even_between_public_addresses() {
    let m = mock(vec![ok(json!({}))]);
    let input = format!("{ADDR}\n{}{OTHER}\n", "abandon\n".repeat(12));
    sochain(&m, &config())
        .env("SOCHAIN_API_KEY", KEY)
        .args(["exposure-batch", "BTC", "-"])
        .write_stdin(input)
        .assert()
        .code(2)
        .stderr(predicate::str::contains("recovery phrase"));
    assert!(m.paths().is_empty());
}

#[test]
fn webhook_event_types_and_rule_replacement() {
    let url = "https://example.org/events";
    for event in [
        "address.key_exposed",
        "block.new",
        "fees.below",
        "fees.above",
        "signal.state_changed",
        "anomaly.triggered",
        "mining.concentration",
    ] {
        let mut args = vec![
            "webhooks",
            "create",
            "--type",
            event,
            "--network",
            "BTC",
            "--url",
            url,
        ];
        let mut body = json!({"type":event,"network":"BTC","url":url});
        match event {
            "address.key_exposed" => {
                args.extend(["--addresses", ADDR]);
                body["addresses"] = json!([ADDR]);
            }
            "block.new" => {}
            "fees.below" | "fees.above" => {
                args.extend(["--threshold", "1.25"]);
                body["threshold"] = json!(1.25);
            }
            _ => {
                args.extend(["--rule", r#"{"window":"7d"}"#]);
                body["rule"] = json!({"window":"7d"});
            }
        }
        operation(
            &args,
            "POST",
            "webhooks",
            Some(body),
            json!({"id":"w1","type":event,"secret":"signing-value"}),
            event,
        );
    }
    operation(
        &["webhooks", "update", "w1", "--rule", r#"{"window":"1d"}"#],
        "PATCH",
        "webhooks/w1",
        Some(json!({"rule":{"window":"1d"}})),
        json!({"id":"w1","rule":{"window":"1d"},"secret":"signing-value"}),
        "1d",
    );
}

#[test]
fn signature_audit_tx_and_address() {
    let m = mock(vec![ok(json!({
        "network":"BTC",
        "txid":TXID,
        "block_height":900000,
        "verdict":"danger",
        "warnings":[{"code":"duplicate_nonce_same_key","severity":"danger","title":"Duplicate signature nonce (r) on the same key","detail":"Stop using this signer."}],
        "summary":{"txs_scanned":1,"inputs_scanned":2,"signatures_analyzed":2,"ecdsa_signatures":2,"schnorr_signatures":0,"duplicate_r_groups":1,"non_low_s_count":1,"non_strict_der_count":0,"short_r_count":0,"risky_sighash_count":0,"truncated":false},
        "duplicate_nonces":[{"scheme":"ecdsa","scope":"same_key","r_hex":"001122","r_bytes":32,"count":2}],
        "anomalies":[{"txid":TXID,"input_index":1,"scheme":"ecdsa","kind":"non_low_s","severity":"caution","detail":"high-S"}]
    }))]);
    sochain(&m, &config())
        .args(["sig-audit", "tx", "btc", TXID])
        .assert()
        .success()
        .stdout(predicate::str::contains("danger"))
        .stdout(predicate::str::contains("Duplicate nonces"))
        .stdout(predicate::str::contains("same_key"))
        .stdout(predicate::str::contains("Anomalies"))
        .stdout(predicate::str::contains("non_low_s"));
    assert_eq!(
        m.paths(),
        vec![format!("/api/v3/signature_audit/BTC/tx/{TXID}")]
    );
    assert_eq!(m.request(0).method, "GET");

    let m = mock(vec![ok(json!({
        "network":"BTC",
        "address":ADDR,
        "verdict":"ok",
        "warnings":[],
        "summary":{"txs_scanned":10,"inputs_scanned":12,"signatures_analyzed":12,"ecdsa_signatures":12,"schnorr_signatures":0,"duplicate_r_groups":0,"non_low_s_count":0,"non_strict_der_count":0,"short_r_count":0,"risky_sighash_count":0,"truncated":false},
        "duplicate_nonces":[],
        "anomalies":[]
    }))]);
    sochain(&m, &config())
        .env("SOCHAIN_API_KEY", KEY)
        .args(["sig-audit", "address", "btc", ADDR, "--limit", "10"])
        .assert()
        .success()
        .stdout(predicate::str::contains("ok"))
        .stdout(predicate::str::contains("Duplicate nonces").not())
        .stdout(predicate::str::contains("Anomalies").not());
    assert_eq!(
        m.paths(),
        vec![format!("/api/v3/signature_audit/BTC/{ADDR}?limit=10")]
    );
    assert_eq!(m.request(0).method, "GET");
}
