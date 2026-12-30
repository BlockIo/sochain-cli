//! `sochain schema`: a machine-readable description of every command, for
//! tool-calling agents. Keep it in step with cli.rs and AGENTS.md.

use serde_json::{Value, json};

pub fn schema() -> Value {
    json!({
        "name": "sochain",
        "version": env!("CARGO_PKG_VERSION"),
        "api": "https://sochain.com/api/v3",
        "openapi": "https://sochain.com/api/v3/openapi.json",
        "terms_of_service": "https://sochain.com/terms",
        "networks": ["BTC", "LTC", "DOGE", "ZEC", "BTCTEST", "LTCTEST", "DOGETEST", "ZECTEST"],
        "output": {
            "csv": "--csv on analytics and filtered transaction history takes precedence over JSON on stdout",
            "text": "plain English on stdout (default)",
            "json": "--json or SOCHAIN_JSON=1: the API's reply, unchanged, on stdout",
        },
        "envelope": {
            "success": { "status": "success", "data": "<per command>" },
            "failure": {
                "status": "fail",
                "data": {
                    "error_message": "string",
                    "code": "BAD_INPUT | NOT_FOUND | UNAVAILABLE | RATE_LIMITED | UNAUTHORIZED | OTHER",
                    "retry_after_secs": "integer, RATE_LIMITED only"
                }
            },
            "failure_stream": "stderr"
        },
        "exit_codes": {
            "0": "ok",
            "1": "other error (OTHER)",
            "2": "bad input: invalid arguments, or rejected by the API (BAD_INPUT)",
            "3": "not found (NOT_FOUND)",
            "4": "SoChain unreachable or unavailable; retry later (UNAVAILABLE)",
            "5": "rate limited after waiting and retrying (RATE_LIMITED)",
            "6": "API key missing, invalid, or out of requests (UNAUTHORIZED)"
        },
        "conventions": {
            "network": "network codes are case-insensitive. Mainnet means BTC, LTC, DOGE or ZEC",
            "lists": "bulk addresses and transaction IDs accept multiple arguments, commas or - for stdin (one per line, up to 1000 unless specified)",
            "amounts": "decimal strings in the network's coin with 8 decimals, e.g. \"0.00112405\"; never floats",
            "times": "unix seconds",
            "time_inputs": "unix seconds, a UTC date (YYYY-MM-DD) or an RFC 3339 timestamp",
            "prices": "objects {value, currency}; USD unless --currency; always 0 on testnets"
        },
        "global_flags": {
            "--json": "JSON output (env SOCHAIN_JSON)",
            "--timeout <SECS>": "per-request timeout, default 30 (env SOCHAIN_TIMEOUT)",
            "--currency <CODE>": "prices in this currency for price, transaction, transactions (including buckets), block, latest-blocks and the price_usd chart (env SOCHAIN_CURRENCY)"
        },
        "auth": {
            "key": "required for account, buckets, webhooks and key-exposure-batch. Read from SOCHAIN_API_KEY, else from the file saved by `sochain auth login`",
            "header": "API-KEY, sent only to sochain.com",
            "webhooks": "Raw JSON can include webhook signing secrets even on reads."
        },
        "commands": commands(),
    })
}

fn commands() -> Value {
    let mut commands = basic_commands();
    if let (Some(map), Value::Object(more)) = (commands.as_object_mut(), report_commands()) {
        map.extend(more);
    }
    commands
}

fn basic_commands() -> Value {
    json!({
        "balance <network> <address> [--height N | --time T]": {
            "api": "GET /balance/{network}/{address}",
            "data": "confirmed, unconfirmed; with --height or --time: address, height, time, block_hash, confirmed, tip_height"
        },
        "address-summary <network> <address>": {
            "aliases": ["address"],
            "api": "GET /address_summary/{network}/{address}",
            "data": "txs_sent, txs_received, txs_total, confirmed_balance, unconfirmed_balance, confirmed_received, first_active{height,time}, last_active{height,time}"
        },
        "transactions <network> <address> [--page N]": {
            "aliases": ["txs"],
            "api": "GET /transactions/{network}/{address}/{page}",
            "data": "transactions[{hash, value_sent, value_received, balance_change, time, block|null, price}]",
            "notes": "10 per page; unconfirmed first, then newest first"
        },
        "transactions <network> <address> [filters]": {
            "api": "GET /transactions/{network}/{address}?from_height&to_height&from_time&to_time&direction&unconfirmed&page_size&cursor",
            "filters": "--from-height, --to-height, --from-time, --to-time, --direction in|out|both, --unconfirmed include|exclude|only, --page-size 1-100, --cursor, --csv (page size up to 500)",
            "data": "transactions[...], next_cursor|null, page_size, from_height, to_height, direction, unconfirmed, tip_height, reorged?, fork_height?",
            "notes": "send next_cursor back with --cursor until it is null; a short or empty page with a cursor is not the end; after a reorg rows may repeat, so deduplicate by hash. --csv prints CSV on stdout and the next cursor on stderr"
        },
        "transaction-counts <network> <address>": {
            "aliases": ["counts"],
            "api": "GET /transaction_counts/{network}/{address}",
            "data": "sent, received, total"
        },
        "unspent-outputs <network> <address> [--page N]": {
            "aliases": ["utxos", "unspent"],
            "api": "GET /unspent_outputs/{network}/{address}/{page}",
            "data": "outputs[{hash, index, script, address, value, block|null, tx_hex}]",
            "notes": "10 per page, oldest first"
        },
        "is-valid-address <network> <address>": {
            "aliases": ["validate"],
            "api": "GET /is_valid_address/{network}/{address}",
            "data": "is_valid (boolean; an invalid address is not an error)"
        },
        "transaction <network> <txid>": {
            "aliases": ["tx"],
            "api": "GET /transaction/{network}/{hash}",
            "data": "hash, confirmations, size, vsize, weight, version, locktime, block_hash, block_height|null, time, inputs_n, outputs_n, inputs_value, outputs_value, fee, price, inputs[{index, value, address, previous_output{hash,index}, ...}], outputs[{index, value, address, type, script, spent, ...}], shielded? (Zcash), mweb labels (Litecoin), kind (payment, coinjoin, inscription, ... or null), heuristic (true when kind is a guess, null with no kind)"
        },
        "transaction-status <network> <txid>": {
            "aliases": ["status"],
            "api": "GET /transaction_status/{network}/{hash}",
            "data": "network, hash, status (pending | mined | replaced | dropped | expired | unknown), block_height, confirmations, replaced_by, replaced_by_status, replaced_by_height, replaced_ancestor, removed_at"
        },
        "block <network> <height|hash|latest>": {
            "api": "GET /block/{network}/{hash_or_height} (latest: GET /best_block_hash/{network} first)",
            "data": "height, hash, time, confirmations, num_txs, size, weight, version, nonce, bits, difficulty, merkleroot, previous_block_hash, next_block_hash|null, is_orphan, reward, fees, value_out, price, txs[txid], mweb? (Litecoin)"
        },
        "latest-blocks <network>": {
            "aliases": ["blocks"],
            "api": "GET /latest_blocks_summary/{network}",
            "data": "blocks[{height, time, num_txs, size, weight, version, difficulty, price, miner, reward_and_fees}], newest first"
        },
        "best-block-hash <network>": {
            "api": "GET /best_block_hash/{network}",
            "data": "hash"
        },
        "network-info <network>": {
            "aliases": ["network"],
            "api": "GET /network_info/{network}",
            "data": "block_count, best_block_hash, hashrate, mempool{mempool_txs, mempool_size, updated_at, loading (true while the mempool is still being read in; counts can be low), blocks[{block_num, num_txs, size, weight, min_fee_rate, median_fee_rate, max_fee_rate, *_precise}]}"
        },
        "fees <network>": {
            "api": "GET /network_info/{network}",
            "data": "network, unit (sat/vB, lit/vB, koinu/vB or zat/action), suggested_fee_rate (the next block's median rounded up to a whole unit, a number), mempool_txs, mempool_size, blocks (as in network-info)",
            "notes": "unlike other commands, --json reshapes the API reply to the fee fields"
        },
        "price <network> [--time T]": {
            "api": "GET /price/{network} or GET /price/{network}/{unix_timestamp}",
            "data": "value, currency, as_of? (the latest price only)",
            "notes": "--time takes unix seconds or a date and gives that UTC day's opening price"
        },
        "rich-list <network> [--page N] [--page-size 25|50|100]": {
            "aliases": ["richlist", "top"],
            "api": "GET /rich_list/{network}?page&page_size",
            "data": "height, time, supply, page, page_size, total_rows, rows[{rank, address, balance, share_of_supply, tx_count, received, sent, first_seen, last_seen, delta_24h, delta_7d}]",
            "notes": "top 1,000 holders; Zcash counts the transparent pool only"
        },
        "address-rank <network> <address>": {
            "aliases": ["rank"],
            "api": "GET /address_rank/{network}/{address}",
            "data": "address, balance, rank|null, rank_limit, share_of_supply"
        },
        "balance-history <network> <address> [--interval day|week|month] [--from T] [--to T] [--last N]": {
            "api": "GET /balance_history/{network}/{address}?interval&from&to",
            "data": "address, interval, points[{t (start of the period), height, v (balance at the end of the period), received, sent, tx_in, tx_out}]",
            "notes": "--last limits text output only"
        },
        "address-poisoning <network> <address> [--limit N]": {
            "aliases": ["poisoning"],
            "api": "GET /address_poisoning/{network}/{address}?limit",
            "data": "address, building, findings[{sender (the look-alike), imitates, dust_txid, amount, real_txid, real_height, real_amount, receiver_paid, shared_prefix, shared_suffix, sender_kind, sender_txs, height, confirmed}]"
        },
        "address-counterparties <network> <address> [--limit N]": {
            "aliases": ["counterparties"],
            "api": "GET /address_counterparties/{network}/{address}?limit",
            "data": "address, window_blocks, from_height, building, counterparties[{address, direction (sent | received), amount, txid, height}]"
        },
        "key-exposure <network> <address>": {
            "aliases": ["exposure"],
            "api": "GET /key_exposure/{network}/{address}?prefer",
            "flags": "AUTO detects a mainnet, with optional --prefer BTC|LTC",
            "data": "network, address, status (hidden_p2wsh | hidden | unused_hidden | exposed_reused | exposed_p2pk | exposed_taproot | unused_taproot | empty_used | empty_taproot | private_mweb | shielded_zcash | segwit_v2 | witness_unknown | anchor), exposed, has_balance|null, post_quantum, label, script_type, summary, balance|null, txs_received|null, txs_sent|null",
            "notes": "mainnet BTC, LTC, DOGE and ZEC only (testnets are refused, exit 2); the nullable fields are null for MWEB and shielded Zcash addresses"
        },
        "chart <network> <series> [--interval block|minute|hour|day] [--from N] [--to N] [--last N]": {
            "api": "GET /charts/{network}/{series}/{interval}?from&to",
            "data": "series, interval, points[{t, v, height?}], oldest first; v is a number, an amount string or an object",
            "notes": "series and intervals: https://sochain.com/docs/charts/series; --last limits text output only"
        },
        "account": {
            "api": "GET /account_info (needs a key)",
            "data": "the account object, without the envelope: plan{name, max_monthly_requests, current_period_ends_at, will_renew_at_period_end, ...}, num_requests_used{today, yesterday, this_month}, quota_resets_in_seconds, key{name, access}, last_login_at"
        },
        "auth login [--no-verify]": {
            "does": "read a key from a hidden prompt or stdin, check it with GET /account_info, and save it readable only by you",
            "data": "saved_to, verified, plan, key_name"
        },
        "auth logout": { "data": "removed, path, env_key_set" },
        "auth status": { "data": "key: null, or {source: {kind: env | file, ...}} with account" },
        "skill install [--project | --dir DIR] [--print] [--force]": {
            "does": "download the SoChain agent skill from sochain.com, verify its published sha256 digest, and install it for Claude Code (~/.claude/skills) and Codex (~/.agents/skills)",
            "source": "https://sochain.com/.well-known/agent-skills/index.json"
        },
        "skill status [--project | --dir DIR]": {},
        "skill uninstall [--project | --dir DIR] [--force]": {},
        "mcp install [--use-api-key] [--project] [--print] [--force]": {
            "does": "add https://sochain.com/mcp to Codex and Claude Code with their own `mcp add` commands; --print shows the setup for other apps"
        },
        "mcp status": {},
        "mcp uninstall [--project] [--force]": {},
        "schema": { "does": "print this description" },
        "guide": { "does": "print the usage guide for scripts and AI agents" }
    })
}

fn report_commands() -> Value {
    const WEBHOOK: &str = "id, type, network, url, bucket?, notify_at[]?, threshold?, label?, rule?, status?, verified?, verify_error?, secret?";
    json!({
        "analytics overview <mainnet> [--csv]": {
            "api": "GET /analytics/{network}/overview?format",
            "data": "sync, catalog.total_metrics, kpis[{id,name,value,unit}], producers.items[], anomalies[], signals, cohorts, quantum_exposure, blockspace_24h, reserves"
        },
        "analytics series <mainnet> [--metrics LIST] [--index day1|hour1] [--from T | --last N] [--to T] [--csv]": {
            "api": "GET /analytics/{network}/series?metrics&index&from&to&format",
            "data": "network, index, computed_height, dataset_rev, timestamps[], heights[], series{metric:{unit,aggregation,values[]}}",
            "notes": "1–12 comma-separated metrics. --last counts UTC intervals including the current one or accepts h/d/w/y durations. Converted locally to from/to. Date ends include the last second."
        },
        "analytics anomalies <mainnet> [--window 1d|7d|30d|1y] [--limit 1-50] [--csv]": {
            "api": "GET /analytics/{network}/anomalies?window&limit&format",
            "data": "network, computed_height, as_of_unix, dataset_rev, methodology_version, anomalies[]"
        },
        "analytics signals <mainnet> [--clock fleet|hour1|day1|spot|tip|all] [--family NAME] [--state up|down|neutral|active|inactive|all] [--limit 1-300] [--csv]": {
            "api": "GET /analytics/{network}/signals?clock&family&state&limit&format",
            "data": "schema, registry, revision, published_at, cuts[], markets[], rows[{id,clock,state,value,bounds,...}]"
        },
        "address-safety <mainnet> <address> [--sender ADDRESS]": {
            "aliases":["safety"], "api":"GET /address_safety/{network}/{address}?sender",
            "data":"network, address, sender, verdict, warnings[], exposure, activity, entity, poisoning"
        },
        "transaction-risk <network> <txid>": {
            "aliases":["risk"], "api":"GET /transaction_risk/{network}/{txid}",
            "data":"network, txid, status, confirmations, risk_level, factors[], rbf_signaling, projection, fee, outputs_summary"
        },
        "utxo-hygiene <network> <address> [--limit 1-100]": {
            "aliases":["hygiene"], "api":"GET /utxo_hygiene/{network}/{address}?limit",
            "data":"network, address, verdict, warnings[], poisoning_check, summary, flagged_utxos[], flags_truncated"
        },
        "quantum-exposure <mainnet>": {
            "aliases":["quantum"], "api":"GET /quantum_exposure/{network}",
            "data":"network, as_of, price_usd, supply, buckets, deltas, privacy_pools, pq_transactions"
        },
        "pq-transactions <network> [--filter all|verified|unspent] [--scheme NAME] [--status NAME] [--unspent] [--page N] [--limit 1-100]": {
            "aliases":["pq"], "api":"GET /pq/{network}/transactions?filter&scheme&status&unspent&page&limit",
            "data":"network, total_txs, filtered_total, verified_count, consensus_enforced_count, unspent_locks_count, unspent_locked_value, by_scheme, by_status, indexed_to_height, page, limit, transactions[]"
        },
        "signature-audit tx <network> <txid>": {
            "aliases":["sig-audit tx"], "api":"GET /signature_audit/{network}/tx/{txid}",
            "data":"network, txid, block_height?, verdict, warnings[], summary, duplicate_nonces[], anomalies[]"
        },
        "signature-audit address <network> <address> [--limit 1-50]": {
            "aliases":["sig-audit address", "signature-audit addr"], "api":"GET /signature_audit/{network}/{address}?limit",
            "data":"network, address, verdict, warnings[], summary, duplicate_nonces[], anomalies[], coverage?",
            "notes":"Requires a Hobby or higher API key (read-only keys accepted). Public addresses only."
        },
        "key-exposure-batch <mainnet|AUTO> <addresses...|-> [--prefer BTC|LTC]": {
            "aliases":["exposure-batch"], "api":"POST /key_exposure/batch",
            "body":"network, addresses[1-50], prefer? (AUTO only)",
            "data":"network, results[] in input order (exposure or address and error), summary",
            "notes":"Read-only. Requires a key. Each entry costs one request."
        },
        "buckets list": {"api":"GET /buckets","data":"buckets[{bucket,network,num_addresses,version,created,modified}]"},
        "buckets get <bucket>": {"api":"GET /buckets/{bucket}","data":"bucket, network, num_addresses, version, created, modified"},
        "buckets create <network> <name>": {"api":"POST /buckets","body":"network, name","data":"bucket, network, num_addresses, version, created, modified"},
        "buckets delete <bucket>": {"api":"DELETE /buckets/{bucket}","data":"bucket, deleted"},
        "buckets addresses <bucket> [--page N]": {
            "api":"GET /buckets/{bucket}/addresses or GET /buckets/{bucket}/addresses/{page}",
            "data":"bucket, network, page, page_size, addresses[{address,confirmed,unconfirmed,tx_count,...}], next_cursor, version"
        },
        "buckets add-addresses <bucket> <addresses...|->": {
            "api":"POST /buckets/{bucket}/addresses","body":"addresses[1-1000]","data":"bucket, version, added, already_member, rejected[]"
        },
        "buckets remove-addresses <bucket> <addresses...|->": {
            "api":"DELETE /buckets/{bucket}/addresses","body":"addresses[1-1000]","data":"bucket, version, removed, not_member"
        },
        "buckets balance <bucket> [--height N | --time T] [--members]": {
            "api":"GET /buckets/{bucket}/balance?height&time&members",
            "data":"bucket, network, confirmed, unconfirmed? or height, time, block_hash, members[]? (--members requires --height or --time)"
        },
        "buckets summary <bucket>": {"api":"GET /buckets/{bucket}/summary","data":"bucket, network, num_addresses, txs_total, confirmed_balance, unconfirmed_balance, confirmed_received, funded_addresses, version, ..."},
        "buckets transactions <bucket> [--page N | filters]": {
            "api":"GET /buckets/{bucket}/transactions?from_height&to_height&from_time&to_time&direction&unconfirmed&page_size&cursor&format&currency or GET /buckets/{bucket}/transactions/{page}?currency",
            "filters":"--from-height, --to-height, --from-time, --to-time, --direction in|out|both, --unconfirmed include|exclude|only, --page-size 1-100 (500 with --csv), --cursor, --csv",
            "data":"bucket, network, transactions[], next_cursor, tip_height, version?, page?, reorged?"
        },
        "buckets unspent-outputs <bucket> [--page N]": {
            "aliases":["utxos","unspent"],"api":"GET /buckets/{bucket}/unspent_outputs or GET /buckets/{bucket}/unspent_outputs/{page}",
            "data":"outputs[{hash,index,address,value,block,...}], total, page, next_cursor, tip_height, version, bucket, network"
        },
        "buckets exposure <bucket> [--limit 1-500]": {"api":"GET /buckets/{bucket}/exposure?limit","data":"bucket, network, version, as_of, rules_version, summary, exposed_funded[]"},
        "buckets utxo-hygiene <bucket> [--limit 1-100]": {"aliases":["hygiene"],"api":"GET /buckets/{bucket}/utxo_hygiene?limit","data":"bucket, network, version, as_of, verdict, warnings[], summary, flagged_utxos[], flags_truncated"},
        "webhooks list [--limit 1-500] [--cursor CURSOR]": {"api":"GET /webhooks?limit&cursor","data":"webhooks[], next_cursor"},
        "webhooks get <id>": {"api":"GET /webhooks/{id}","data":WEBHOOK},
        "webhooks create --type EVENT --url HTTPS [--network NET] [--bucket NAME | --addresses LIST | --transactions LIST] [--notify-at LIST] [--label TEXT] [--threshold RATE] [--rule JSON]": {
            "api":"POST /webhooks","events":crate::webhooks::EVENTS,
            "body":"type, url, network (required unless bucket supplied), bucket?, addresses[]?, transactions[]?, notify_at[]? (0-100, transaction.confirmation starts at 1), label?, threshold?, rule? (object)",
            "data":WEBHOOK, "notes":"Text prints the signing secret once. Save it securely."
        },
        "webhooks update <id> [--url HTTPS] [--status active|paused] [--label TEXT] [--notify-at LIST] [--threshold RATE] [--rule JSON]": {
            "api":"PATCH /webhooks/{id}", "body":"at least one of url, status, label, notify_at[], threshold or rule (object)", "data":WEBHOOK
        },
        "webhooks delete <id>": {"api":"DELETE /webhooks/{id}","data":"id, deleted"},
        "webhooks verify <id>": {"api":"POST /webhooks/{id}/verify","data":WEBHOOK},
        "webhooks test <id>": {"api":"POST /webhooks/{id}/test","data":"id, queued"},
        "webhooks deliveries <id>": {"api":"GET /webhooks/{id}/deliveries","data":"id, deliveries[]"},
        "webhooks add-addresses <id> <addresses...|->": {"api":"POST /webhooks/{id}/addresses","body":"addresses[1-1000]","data":"id, added, num_addresses"},
        "webhooks remove-addresses <id> <addresses...|->": {"api":"DELETE /webhooks/{id}/addresses","body":"addresses[1-1000]","data":"id, removed"},
        "webhooks add-transactions <id> <txids...|->": {"api":"POST /webhooks/{id}/transactions","body":"transactions[1-1000]","data":"id, added"},
    })
}
