#!/usr/bin/env python3
"""Checks the SoChain OpenAPI description against what the CLI relies on:

1. the HTTP methods, paths and parameters used by the CLI still exist, and
2. every field the text output requires (the non-Option fields of
   src/model.rs) is still present and never null. New reports check required
   response fields, allowing nullable values and future additions.

Keep the lists below in step with src/commands.rs and src/model.rs.
Usage: check-api-contract.py [spec.json]  (default: the live spec)
"""

import json
import sys
import urllib.request

SPEC_URL = "https://sochain.com/api/v3/openapi.json"

LEGACY_GET = [
    "/balance/{network}/{address}",
    "/address_summary/{network}/{address}",
    "/transactions/{network}/{address}/{page}",
    "/transactions/{network}/{address}",
    "/transaction_counts/{network}/{address}",
    "/unspent_outputs/{network}/{address}/{page}",
    "/is_valid_address/{network}/{address}",
    "/transaction/{network}/{hash}",
    "/transaction_status/{network}/{hash}",
    "/block/{network}/{hash_or_height}",
    "/latest_blocks_summary/{network}",
    "/best_block_hash/{network}",
    "/network_info/{network}",
    "/price/{network}",
    "/price/{network}/{unix_timestamp}",
    "/rich_list/{network}",
    "/address_rank/{network}/{address}",
    "/balance_history/{network}/{address}",
    "/address_poisoning/{network}/{address}",
    "/address_counterparties/{network}/{address}",
    "/key_exposure/{network}/{address}",
    "/charts/{network}/{series}/{interval}",
    "/account_info",
]

# Response data fields guaranteed across every successful JSON variant.
# Analytics declares only an object, so check its envelope, parameters and
# CSV support here. Integration tests cover the actual rows.
REPORTS = {
    ("GET", "/address_safety/{network}/{address}"): "network address sender verdict warnings exposure activity entity poisoning",
    ("GET", "/analytics/{network}/anomalies"): "",
    ("GET", "/analytics/{network}/overview"): "",
    ("GET", "/analytics/{network}/series"): "",
    ("GET", "/analytics/{network}/signals"): "",
    ("GET", "/buckets"): "buckets",
    ("POST", "/buckets"): "bucket network num_addresses version",
    ("GET", "/buckets/{bucket}"): "bucket network num_addresses version",
    ("DELETE", "/buckets/{bucket}"): "bucket deleted",
    ("POST", "/buckets/{bucket}/addresses"): "bucket version added already_member rejected",
    ("DELETE", "/buckets/{bucket}/addresses"): "bucket version removed not_member",
    ("GET", "/buckets/{bucket}/addresses"): "addresses",
    ("GET", "/buckets/{bucket}/addresses/{page}"): "addresses",
    ("GET", "/buckets/{bucket}/balance"): "bucket network num_addresses confirmed",
    ("GET", "/buckets/{bucket}/exposure"): "bucket network version as_of rules_version summary exposed_funded",
    ("GET", "/buckets/{bucket}/summary"): "bucket num_addresses txs_sent txs_received txs_total confirmed_balance unconfirmed_balance confirmed_received funded_addresses version",
    ("GET", "/buckets/{bucket}/transactions"): "transactions",
    ("GET", "/buckets/{bucket}/transactions/{page}"): "transactions",
    ("GET", "/buckets/{bucket}/unspent_outputs"): "outputs",
    ("GET", "/buckets/{bucket}/unspent_outputs/{page}"): "outputs",
    ("GET", "/buckets/{bucket}/utxo_hygiene"): "bucket version as_of network verdict warnings poisoning_check summary flagged_utxos flags_truncated",
    ("POST", "/key_exposure/batch"): "network results summary",
    ("GET", "/key_exposure/{network}/{address}"): "network address status exposed has_balance post_quantum label script_type summary balance txs_received txs_sent",
    ("GET", "/pq/{network}/transactions"): "network total_txs filtered_total verified_count consensus_enforced_count unspent_locks_count unspent_locked_value by_scheme by_status page limit transactions",
    ("GET", "/quantum_exposure/{network}"): "network as_of price_usd supply buckets deltas privacy_pools pq_transactions",
    ("GET", "/signature_audit/{network}/tx/{txid}"): "network verdict warnings summary duplicate_nonces anomalies",
    ("GET", "/signature_audit/{network}/{address}"): "network verdict warnings summary duplicate_nonces anomalies",
    ("GET", "/transaction_risk/{network}/{txid}"): "network txid status confirmations block_height transaction_available replaced_by replaced_by_status replaced_by_height replaced_ancestor removed_at risk_level factors rbf_signaling projection fee outputs_summary",
    ("GET", "/utxo_hygiene/{network}/{address}"): "address network verdict warnings poisoning_check summary flagged_utxos flags_truncated",
    ("GET", "/webhooks"): "webhooks",
    ("POST", "/webhooks"): "id type network url",
    ("GET", "/webhooks/{id}"): "id type network url",
    ("PATCH", "/webhooks/{id}"): "id type network url",
    ("DELETE", "/webhooks/{id}"): "id deleted",
    ("POST", "/webhooks/{id}/addresses"): "id added num_addresses",
    ("DELETE", "/webhooks/{id}/addresses"): "id removed",
    ("GET", "/webhooks/{id}/deliveries"): "id deliveries",
    ("POST", "/webhooks/{id}/test"): "id queued",
    ("POST", "/webhooks/{id}/transactions"): "id added",
    ("POST", "/webhooks/{id}/verify"): "id type network url",
}

QUERY = {
    ("GET", "/address_safety/{network}/{address}"): "sender",
    ("GET", "/analytics/{network}/anomalies"): "window limit format",
    ("GET", "/analytics/{network}/overview"): "format",
    ("GET", "/analytics/{network}/series"): "metrics index from to format",
    ("GET", "/analytics/{network}/signals"): "clock family state limit format",
    ("GET", "/buckets/{bucket}/balance"): "height time members",
    ("GET", "/buckets/{bucket}/exposure"): "limit",
    ("GET", "/buckets/{bucket}/transactions"): "from_height to_height from_time to_time direction unconfirmed page_size cursor format currency",
    ("GET", "/buckets/{bucket}/transactions/{page}"): "currency",
    ("GET", "/buckets/{bucket}/utxo_hygiene"): "limit",
    ("GET", "/key_exposure/{network}/{address}"): "prefer",
    ("GET", "/pq/{network}/transactions"): "filter scheme status unspent page limit",
    ("GET", "/signature_audit/{network}/{address}"): "limit",
    ("GET", "/utxo_hygiene/{network}/{address}"): "limit",
    ("GET", "/webhooks"): "limit cursor",
}

# Required and optional JSON body properties sent by the CLI.
BODIES = {
    ("POST", "/buckets"): ("name network", ""),
    ("POST", "/buckets/{bucket}/addresses"): ("addresses", ""),
    ("DELETE", "/buckets/{bucket}/addresses"): ("addresses", ""),
    ("POST", "/key_exposure/batch"): ("network addresses", "prefer"),
    ("POST", "/webhooks"): ("type url", "network bucket addresses transactions notify_at label threshold rule"),
    ("PATCH", "/webhooks/{id}"): ("", "url status label notify_at threshold rule"),
    ("POST", "/webhooks/{id}/addresses"): ("addresses", ""),
    ("DELETE", "/webhooks/{id}/addresses"): ("addresses", ""),
    ("POST", "/webhooks/{id}/transactions"): ("transactions", ""),
}

# (component schema, path to an object inside it, fields the CLI requires)
REQUIRED = [
    ("Balance", [], ["confirmed"]),
    ("AddressSummary", [], ["txs_sent", "txs_received", "txs_total", "confirmed_balance",
                            "unconfirmed_balance", "confirmed_received"]),
    ("AddressTransactions", [], ["transactions"]),
    ("AddressTransaction", [], ["hash", "balance_change", "time"]),
    ("TransactionCounts", [], ["sent", "received", "total"]),
    ("UnspentOutputs", [], ["outputs"]),
    ("UnspentOutput", [], ["hash", "index", "value"]),
    ("IsValidAddress", [], ["is_valid"]),
    ("Transaction", [], ["hash", "confirmations", "size", "time", "fee", "inputs", "outputs"]),
    ("TransactionOutput", [], ["value"]),
    ("TransactionStatus", [], ["status"]),
    ("Block", [], ["height", "hash", "time", "confirmations", "num_txs", "size",
                   "difficulty", "reward", "fees", "value_out"]),
    ("LatestBlocks", [], ["blocks"]),
    ("LatestBlock", [], ["height", "time", "num_txs", "reward_and_fees"]),
    ("BestBlockHash", [], ["hash"]),
    ("NetworkInfo", [], ["block_count", "best_block_hash", "hashrate", "mempool"]),
    ("NetworkInfo", ["mempool"], ["mempool_txs", "mempool_size"]),
    ("ProjectedBlock", [], ["block_num", "num_txs", "min_fee_rate", "median_fee_rate",
                            "max_fee_rate"]),
    ("PriceData", [], ["value", "currency"]),
    ("RichList", [], ["height", "supply", "page", "page_size", "total_rows", "rows"]),
    ("RichList", ["rows", "[]"], ["rank", "balance"]),
    ("AddressRank", [], ["address", "balance"]),
    ("BalanceHistory", [], ["interval", "points"]),
    ("BalanceHistory", ["points", "[]"], ["t", "v", "received", "sent"]),
    ("AddressPoisoning", [], ["address", "findings"]),
    ("AddressPoisoning", ["findings", "[]"], ["sender", "imitates"]),
    ("Counterparties", [], ["address", "counterparties"]),
    ("Counterparties", ["counterparties", "[]"], ["address", "direction", "amount", "txid"]),
    ("KeyExposure", [], ["address", "exposed", "label", "script_type", "summary"]),
    ("Chart", [], ["series", "interval", "points"]),
    ("ChartPoint", [], ["t"]),
]


def main():
    if len(sys.argv) > 1:
        with open(sys.argv[1]) as f:
            spec = json.load(f)
    else:
        request = urllib.request.Request(
            SPEC_URL, headers={"User-Agent": "sochain-cli-contract-check"}
        )
        with urllib.request.urlopen(request, timeout=30) as r:
            spec = json.load(r)

    def res(s):
        while isinstance(s, dict) and "$ref" in s:
            node = spec
            for key in s["$ref"].lstrip("#/").split("/"):
                node = node[key]
            s = node
        return s

    def merge(s):
        s = res(s)
        if "allOf" in s:
            m = {"properties": {}, "required": []}
            for part in s["allOf"]:
                part = merge(part)
                m["properties"].update(part.get("properties", {}))
                m["required"] += part.get("required", [])
            return m
        return s

    def nullable(s):
        s = res(s)
        t = s.get("type")
        if t == "null" or (isinstance(t, list) and "null" in t):
            return True
        if None in s.get("enum", []):
            return True
        return any(nullable(x) for x in s.get("anyOf", []) + s.get("oneOf", []))

    problems = []
    paths = spec.get("paths", {})
    endpoints = {("GET", path) for path in LEGACY_GET} | REPORTS.keys()
    for key in sorted(endpoints):
        method, path = key
        label = f"{method} {path}"
        op = paths.get(path, {}).get(method.lower())
        if not op:
            problems.append(f"{label} is not in the spec")
            continue
        if key not in REPORTS:
            continue

        params = [res(p) for p in op.get("parameters", [])]
        names = {p["name"] for p in params if p["in"] == "query"}
        for name in QUERY.get(key, "").split():
            if name not in names:
                problems.append(f"{label} no longer takes {name}")

        if key in BODIES:
            content = res(op.get("requestBody", {})).get("content", {})
            body = merge(content.get("application/json", {}).get("schema", {}))
            required, optional = BODIES[key]
            for field in required.split() + optional.split():
                if field not in body.get("properties", {}):
                    problems.append(f"{label} body is missing {field}")
            if set(body.get("required", [])) != set(required.split()):
                problems.append(f"{label} required request fields changed")

            if key == ("POST", "/webhooks"):
                events = res(body.get("properties", {}).get("type", {})).get("enum", [])
                supported = {
                    "address.transaction", "address.poisoning", "address.key_exposed",
                    "transaction.confirmation", "block.new", "fees.below", "fees.above",
                    "metric.crossed", "signal.state_changed", "anomaly.triggered",
                    "mining.concentration",
                }
                for event in sorted(supported.difference(events)):
                    problems.append(f"{label} no longer supports {event}")

        content = res(op.get("responses", {}).get("200", {})).get("content", {})
        if "format" in QUERY.get(key, "").split() and "text/csv" not in content:
            problems.append(f"{label} no longer provides CSV")
        envelope = merge(content.get("application/json", {}).get("schema", {}))
        props = envelope.get("properties", {})
        for field in ("status", "data"):
            if field not in props or field not in envelope.get("required", []):
                problems.append(f"{label} no longer guarantees {field}")
        data = res(props.get("data", {}))
        for variant in data.get("oneOf", data.get("anyOf", [data])):
            node = merge(variant)
            for field in REPORTS[key].split():
                if field not in node.get("properties", {}) or field not in node.get("required", []):
                    problems.append(f"{label} no longer guarantees data.{field}")

    schemas = spec.get("components", {}).get("schemas", {})
    for name, inner, fields in REQUIRED:
        if name not in schemas:
            problems.append(f"schema {name} is missing")
            continue
        node = merge(schemas[name])
        where = name
        for step in inner:
            node = merge(node["items"] if step == "[]" else node.get("properties", {}).get(step, {}))
            where += f".{step}"
        props = node.get("properties", {})
        declared = node.get("required")
        for field in fields:
            if field not in props:
                problems.append(f"{where}.{field} is gone")
            elif declared is not None and field not in declared:
                problems.append(f"{where}.{field} is no longer required")
            elif nullable(props[field]):
                problems.append(f"{where}.{field} can now be null")

    if problems:
        print("The SoChain API no longer guarantees what the CLI relies on:")
        for p in problems:
            print(f"  - {p}")
        sys.exit(1)
    fields = sum(len(f) for _, _, f in REQUIRED) + sum(len(f.split()) for f in REPORTS.values())
    print(f"ok: {len(endpoints)} endpoints and {fields} fields")


if __name__ == "__main__":
    main()
