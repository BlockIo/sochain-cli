# Using `sochain` from scripts and AI agents

`sochain` reads Bitcoin, Litecoin, Dogecoin and Zcash blockchain data from
SoChain. It never needs private keys or sends blockchain transactions.
Bucket and webhook changes modify your SoChain account.

## Rules of thumb

- Network codes are `BTC`, `LTC`, `DOGE`, `ZEC`, or a
  testnet (`BTCTEST`, `LTCTEST`, `DOGETEST`, `ZECTEST`), in any case.
- Add `--json` to any command (or set `SOCHAIN_JSON=1`). stdout is then the
  API's reply, unchanged: `{"status":"success","data":{...}}`. (`account`
  prints the account object without the envelope, as the API sends it.)
- On failure, stdout is empty and stderr has
  `{"status":"fail","data":{"error_message":"...","code":"..."}}`.
- Branch on the exit code:

  | Exit | Code           | Meaning                                             |
  |------|----------------|-----------------------------------------------------|
  | 0    |                | ok                                                  |
  | 1    | `OTHER`        | anything else                                       |
  | 2    | `BAD_INPUT`    | invalid arguments, or the API rejected the input    |
  | 3    | `NOT_FOUND`    | no such network, address, transaction or block      |
  | 4    | `UNAVAILABLE`  | SoChain unreachable or busy; retry later            |
  | 5    | `RATE_LIMITED` | still rate limited after waiting and retrying       |
  | 6    | `UNAUTHORIZED` | API key missing, invalid, or out of requests        |

- Amounts are decimal strings in the network's coin with 8 decimals. Parse
  them as decimals (or integers of the smallest unit), not floats. Times are
  unix seconds.
- Hashes, transaction ids and addresses are always printed in full.
- `sochain schema` prints every command, its API endpoint and its output
  shape as JSON.

## Common tasks

```sh
sochain balance BTC <address> --json               # confirmed + unconfirmed
sochain balance BTC <address> --time 2025-12-31 --json   # at a past time
sochain address-summary LTC <address> --json       # totals, first/last activity
sochain transactions DOGE <address> --json         # 10 latest; --page 2 for more
sochain transactions BTC <address> --from-time 2025-01-01 --direction in --json
                                                   # filtered; follow data.next_cursor with --cursor
sochain transaction BTC <txid> --json              # inputs, outputs, fee
sochain transaction-status BTC <txid> --json       # pending, mined, replaced, dropped...
sochain block LTC latest --json
sochain fees BTC --json                            # data.suggested_fee_rate (sat/vB)
sochain price DOGE --json                          # add --currency EUR for euros
sochain address-poisoning BTC <address> --json     # look-alike senders
sochain key-exposure BTC <address> --json          # is its public key on-chain?
sochain chart BTC tx_count --interval day --json
sochain safety BTC <destination> --sender <sender> --json
sochain risk BTC <txid> --json
sochain hygiene DOGE <address> --limit 20 --json
sochain quantum LTC --json
sochain pq ZEC --filter verified --limit 10 --json
sochain exposure-batch AUTO --prefer BTC - --json < addresses.txt
sochain analytics overview BTC --json
sochain analytics series BTC --metrics mvrv,sopr --index day1 --last 30 --csv
sochain analytics anomalies LTC --window 7d --limit 10 --json
sochain analytics signals BTC --clock tip --state active --json
sochain buckets transactions <bucket> --from-time 2026-01-01 --json
sochain webhooks list --limit 20
```

## Data shapes and account changes

- Analytics, address safety and quantum exposure use mainnets. For series,
  match each metric's `values` by index with `timestamps` and `heights`.
  Preserve nulls. `--last` becomes UTC bounds locally, ending now or at
  `--to`. Use Unix seconds, dates or RFC 3339 timestamps. Overview KPIs
  and anomalies are lists. Read signals from `data.rows`.
- `--csv` takes precedence on stdout. For filtered transaction history,
  look for the next cursor on stderr. For JSON use `data.next_cursor`.
- Exposure batches require a key and cost one request per entry (1–50).
  Inspect `data.results` in input order for individual errors. Bulk address
  and transaction ID inputs accept `-` for stdin, one per line.
- `buckets` and `webhooks` require keys. Use `list` and `get` to inspect
  state before making authorized changes. Bucket and webhook membership
  changes accept up to 1,000 entries. Check bucket `rejected` entries.
  Webhook `verify` and `test` send requests to the configured receiver.
- Protect signing secrets. Webhook creation shows the secret once in text.
  Other text views omit it. Webhook JSON can contain it even on reads.
  Never log it or paste it into a reply.

## API key

Most lookups work without a key: at least 2,500 a day per IP address, more when
there's room. With a key, the
account's plan applies. The CLI reads `SOCHAIN_API_KEY`, or a key saved by
`sochain auth login`; `sochain auth status` shows which is used. Never print
the key or pass it on the command line.

## Teach your agent

`sochain skill install` installs the SoChain skill for Claude Code and Codex
(`--project` for the current project only). `sochain skill status` shows
whether it is current.

`sochain mcp install` adds the SoChain MCP server (`https://sochain.com/mcp`)
to Codex and Claude Code; `--use-api-key` makes it use your key, and `--print`
shows the setup for other apps.

## Safety

The CLI refuses input that looks like a private key or recovery phrase (exit
2, `BAD_INPUT`) without sending it anywhere. Never pass one to it, or to any
website or API.

`address-poisoning` lists look-alike addresses that sent an address dust to
trick its owner into copying them. Surface any finding to the user, and never
suggest copying an address from transaction history.

`key-exposure` (mainnet only) says whether an address shows its public key
on-chain (`data.exposed`): Taproot, legacy P2PK and spent-from addresses do.
`AUTO` supports `--prefer BTC` or `--prefer LTC` for ambiguous addresses.
Hiding a key behind a hash does not make it post-quantum. Balance and counts are null for MWEB and shielded Zcash
addresses.

`signature-audit tx` (keyless) and `signature-audit address` (Hobby+ key,
public addresses only) audit on-chain signatures defensively for duplicate
nonces, non-low-S, non-strict DER, short `r` values and risky sighash flags.

## Limits

SoChain answers at most a few requests at once per account or IP address.
Reads, including exposure batches, retry HTTP 429 up to three times
(30 seconds per wait at most). A longer wait exits immediately with code 5.
HTTP 503 with a numeric `Retry-After` of up to five seconds allows two
retries, then exits with code 4. Account changes are never replayed
automatically. Check current state before retrying a timed-out change.
