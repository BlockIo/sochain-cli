# Changelog

All notable changes to this project are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and the project
follows [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

The public interface covered by semantic versioning is: command and flag
names, environment variables, exit codes, error codes, and the shape of
`--json` output (which is the SoChain API's reply).

## [Unreleased]

## [0.2.0] - 2026-12-30

### Added

- Mainnet analytics overview, metric series, anomalies and signals with
  UTC time ranges and server CSV export.
- Address safety, transaction risk, UTXO hygiene, quantum exposure,
  post-quantum transaction lists, batch key exposure and signature audits
  (`signature-audit tx` and `signature-audit address`). Single and batch
  exposure accept `AUTO` and `--prefer`.
- API-key authenticated buckets, merged history and webhook management
  for all 11 event types. Bulk inputs accept stdin.

### Changed

- Read requests retry busy responses twice at most, waiting up to five
  seconds each time. Rate limits retain their own retry budget.
  Account changes are never replayed automatically.

### Fixed

- Keyless HTTP 403 errors that mention an API key no longer repeat the hint.
- CSV output preserves the server's line endings.

## [0.1.6] - 2026-12-07

Publishes what 0.1.5 contains: the 0.1.5 release build stopped before
anything was published, because GitHub retired a macOS runner it used.

### Fixed

- Apple-silicon release builds run on a current macOS runner.

### Security

- Updated `serde_json` to 1.0.157 (RUSTSEC-2026-0649, RUSTSEC-2026-0650).

## [0.1.5] - 2026-12-05 [not published]

### Added

- `key-exposure <network> <address>` (alias `exposure`): whether an address
  shows its public key on-chain, on mainnet BTC, LTC, DOGE and ZEC.

### Changed

- Zcash spending keys (`secret-extended-key-…`) and recovery phrases written
  with numbers or commas are now refused too, without being sent anywhere.

### Security

- Updated dependencies with published advisories: `quinn-proto` 0.11.19
  (RUSTSEC-2026-0523, RUSTSEC-2026-0524), `quinn-udp` 0.5.16
  (RUSTSEC-2026-0538), `url` 2.5.9 (RUSTSEC-2026-0592), `tokio` 1.54.1
  (RUSTSEC-2026-0386), `rustix` 1.1.6 (RUSTSEC-2026-0486), and the yanked
  `pin-project-lite` 0.2.17.

## [0.1.4] - 2026-10-23

### Security

- Updated the TLS libraries (rustls 0.23.46, rustls-webpki 0.103.16,
  webpki-root-certs 1.0.10) for RUSTSEC-2026-0346 to -0349, RUSTSEC-2026-0382
  and RUSTSEC-2026-0383. Among other fixes, certificates issued through
  distrusted intermediates are no longer accepted.

## [0.1.3] - 2026-10-13

### Changed

- `price` shows the price alone, in the currency asked for.

## [0.1.2] - 2026-10-13

### Changed

- Transaction kinds are written as on sochain.com, such as CoinJoin,
  Lightning close, MWEB peg-in and fee-bumped.

## [0.1.1] - 2026-10-12

### Added

- `transaction` shows what kind of transaction it is (such as a payment,
  CoinJoin or inscription) when SoChain has classified it, and says when the
  kind is a guess.
- `account` shows requests this month against the plan's monthly quota, and
  when the count resets.
- `network-info` and `fees` say when SoChain is still reading the mempool in
  and its counts may be low.

## [0.1.0] - 2026-10-10

### Added

- Lookups for Bitcoin, Litecoin, Dogecoin, Zcash and their testnets:
  `balance`, `address-summary`, `transactions` (paged, filtered or CSV),
  `transaction-counts`, `unspent-outputs`, `is-valid-address`, `transaction`,
  `transaction-status`, `block`, `latest-blocks`, `best-block-hash`,
  `network-info`, `fees`, `price`, `rich-list`, `address-rank`,
  `balance-history`, `address-poisoning`, `address-counterparties`, `chart`
  and `account`.
- Plain-English output by default; `--json` for the API's reply.
- `--currency` for prices in 30 currencies.
- `auth login`, `logout` and `status` to save and check an API key.
- `skill` and `mcp` to set up AI agents.
- `schema` and `guide` for scripts and agents.

[Unreleased]: https://github.com/BlockIo/sochain-cli/compare/v0.2.0...HEAD
[0.2.0]: https://github.com/BlockIo/sochain-cli/compare/v0.1.6...v0.2.0
[0.1.6]: https://github.com/BlockIo/sochain-cli/compare/v0.1.5...v0.1.6
[0.1.5]: https://github.com/BlockIo/sochain-cli/compare/v0.1.4...v0.1.5
[0.1.4]: https://github.com/BlockIo/sochain-cli/compare/v0.1.3...v0.1.4
[0.1.3]: https://github.com/BlockIo/sochain-cli/compare/v0.1.2...v0.1.3
[0.1.2]: https://github.com/BlockIo/sochain-cli/compare/v0.1.1...v0.1.2
[0.1.1]: https://github.com/BlockIo/sochain-cli/compare/v0.1.0...v0.1.1
[0.1.0]: https://github.com/BlockIo/sochain-cli/releases/tag/v0.1.0
