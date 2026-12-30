//! Public address and transaction reports.
use std::io::Write;

use clap::Subcommand;
use serde_json::{Value, json};

use crate::api::Api;
use crate::cli::ExposureNetwork;
use crate::commands::{details, options, print_json, table};
use crate::error::{CliError, Result};
use crate::network::Network;
use crate::secret::{public_list, refuse_secrets};

#[derive(Debug, Subcommand)]
pub enum SignatureAudit {
    /// Audit a transaction's input signatures for nonce reuse and hygiene
    Tx {
        #[arg(ignore_case = true)]
        network: Network,
        txid: String,
    },
    /// Audit an address's recent outgoing signatures across transactions (Hobby+ API key)
    #[command(visible_alias = "addr")]
    Address {
        #[arg(ignore_case = true)]
        network: Network,
        address: String,
        #[arg(long, value_parser = clap::value_parser!(u32).range(1..=50))]
        limit: Option<u32>,
    },
}

#[derive(Debug, Subcommand)]
pub enum Security {
    /// Check a mainnet destination and optionally compare it with a sender
    #[command(visible_alias = "safety")]
    AddressSafety {
        #[arg(ignore_case = true, value_parser = ["BTC", "LTC", "DOGE", "ZEC"])]
        network: String,
        address: String,
        #[arg(long)]
        sender: Option<String>,
    },
    /// Settlement and zero-confirmation risk
    #[command(visible_alias = "risk")]
    TransactionRisk {
        #[arg(ignore_case = true)]
        network: Network,
        txid: String,
    },
    /// Spend costs, recoverable value and flagged outputs
    #[command(visible_alias = "hygiene")]
    UtxoHygiene {
        #[arg(ignore_case = true)]
        network: Network,
        address: String,
        #[arg(long, value_parser = clap::value_parser!(u32).range(1..=100))]
        limit: Option<u32>,
    },
    /// Supply by public-key visibility and post-quantum transaction counts
    #[command(visible_alias = "quantum")]
    QuantumExposure {
        #[arg(ignore_case = true, value_parser = ["BTC", "LTC", "DOGE", "ZEC"])]
        network: String,
    },
    /// Indexed post-quantum transactions
    #[command(visible_alias = "pq")]
    PqTransactions {
        #[arg(ignore_case = true)]
        network: Network,
        #[arg(long, value_parser = ["all", "verified", "unspent"])]
        filter: Option<String>,
        #[arg(long)]
        scheme: Option<String>,
        #[arg(long)]
        status: Option<String>,
        #[arg(long)]
        unspent: bool,
        #[arg(long, value_parser = clap::value_parser!(u32).range(1..))]
        page: Option<u32>,
        #[arg(long, value_parser = clap::value_parser!(u32).range(1..=100))]
        limit: Option<u32>,
    },
    /// Audit transaction or outgoing address signatures for nonce reuse and hygiene
    #[command(subcommand, visible_alias = "sig-audit")]
    SignatureAudit(SignatureAudit),
    /// Public-key visibility for 1–50 addresses (API key required)
    #[command(visible_alias = "exposure-batch")]
    KeyExposureBatch {
        #[command(flatten)]
        target: ExposureNetwork,
        /// Public addresses, or - for one per line from stdin
        #[arg(required = true)]
        addresses: Vec<String>,
    },
}

pub fn txid(input: &str) -> Result<String> {
    refuse_secrets(input)?;
    if input.len() != 64 || !input.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(CliError::BadInput(
            "expected a 64-digit hexadecimal transaction ID".into(),
        ));
    }
    Ok(input.to_ascii_lowercase())
}

impl Security {
    pub fn run(self, api: &Api, json: bool, out: &mut dyn Write) -> Result<()> {
        let env = match &self {
            Self::AddressSafety {
                network,
                address,
                sender,
            } => {
                refuse_secrets(address)?;
                if let Some(sender) = sender {
                    refuse_secrets(sender)?;
                }
                api.get(
                    &["address_safety", &network.to_ascii_uppercase(), address],
                    &options([("sender", sender.clone())]),
                )?
            }
            Self::TransactionRisk { network, txid: id } => {
                api.get(&["transaction_risk", network.code(), &txid(id)?], &[])?
            }
            Self::UtxoHygiene {
                network,
                address,
                limit,
            } => {
                refuse_secrets(address)?;
                api.get(
                    &["utxo_hygiene", network.code(), address],
                    &options([("limit", limit.map(|v| v.to_string()))]),
                )?
            }
            Self::QuantumExposure { network } => {
                api.get(&["quantum_exposure", &network.to_ascii_uppercase()], &[])?
            }
            Self::PqTransactions {
                network,
                filter,
                scheme,
                status,
                unspent,
                page,
                limit,
            } => {
                let query = options([
                    ("filter", filter.clone()),
                    ("scheme", scheme.clone()),
                    ("status", status.clone()),
                    ("unspent", unspent.then(|| "true".into())),
                    ("page", page.map(|v| v.to_string())),
                    ("limit", limit.map(|v| v.to_string())),
                ]);
                api.get(&["pq", network.code(), "transactions"], &query)?
            }
            Self::SignatureAudit(SignatureAudit::Tx { network, txid: id }) => {
                api.get(&["signature_audit", network.code(), "tx", &txid(id)?], &[])?
            }
            Self::SignatureAudit(SignatureAudit::Address {
                network,
                address,
                limit,
            }) => {
                refuse_secrets(address)?;
                api.require_key("signature-audit address")?;
                api.get(
                    &["signature_audit", network.code(), address],
                    &options([("limit", limit.map(|v| v.to_string()))]),
                )?
            }
            Self::KeyExposureBatch { target, addresses } => {
                let addresses = public_list(addresses, 50)?;
                let (network, prefer) = target.resolve()?;
                let mut body = json!({"network":network,"addresses":addresses});
                if let Some(prefer) = prefer {
                    body["prefer"] = json!(prefer);
                }
                api.require_key("key-exposure-batch")?;
                api.post_json(&["key_exposure", "batch"], Some(&body), true)?
            }
        };
        if json {
            return print_json(out, &env);
        }
        let d = &env["data"];
        details(
            out,
            d,
            "network address txid sender verdict risk_level as_of",
        )?;
        match self {
            Self::AddressSafety { .. } => {
                details(
                    out,
                    d,
                    "warnings poisoning activity entity exposure.status exposure.script_type",
                )?;
                writeln!(
                    out,
                    "Only available checks are included. Verify the destination independently."
                )?;
            }
            Self::TransactionRisk { .. } => details(
                out,
                d,
                "status confirmations block_height transaction_available factors replaced_by replaced_by_status replaced_ancestor rbf_signaling projection fee outputs_summary",
            )?,
            Self::UtxoHygiene { .. } => hygiene(out, d)?,
            Self::QuantumExposure { .. } => {
                details(out, d, "supply pq_transactions privacy_pools price_usd")?
            }
            Self::PqTransactions { .. } => {
                details(
                    out,
                    d,
                    "indexed_to_height total_txs filtered_total verified_count consensus_enforced_count unspent_locks_count unspent_locked_value page",
                )?;
                table(
                    out,
                    &d["transactions"],
                    "height txid scheme role status consensus_enforced",
                )?;
            }
            Self::SignatureAudit(_) => {
                details(
                    out,
                    d,
                    "block_height warnings summary.txs_scanned summary.inputs_scanned summary.signatures_analyzed summary.ecdsa_signatures summary.schnorr_signatures summary.duplicate_r_groups summary.non_low_s_count summary.non_strict_der_count summary.short_r_count summary.risky_sighash_count summary.truncated coverage",
                )?;
                if d["duplicate_nonces"]
                    .as_array()
                    .is_some_and(|a| !a.is_empty())
                {
                    writeln!(out, "Duplicate nonces")?;
                    table(
                        out,
                        &d["duplicate_nonces"],
                        "scheme scope r_hex r_bytes count",
                    )?;
                }
                if d["anomalies"].as_array().is_some_and(|a| !a.is_empty()) {
                    writeln!(out, "Anomalies")?;
                    table(
                        out,
                        &d["anomalies"],
                        "txid input_index scheme kind severity detail",
                    )?;
                }
            }
            Self::KeyExposureBatch { .. } => {
                details(
                    out,
                    d,
                    "summary.total summary.checked summary.errors summary.exposed_count",
                )?;
                table(
                    out,
                    &d["results"],
                    "network address status exposed balance error",
                )?;
            }
        }
        Ok(())
    }
}

pub fn hygiene(out: &mut dyn Write, d: &Value) -> Result<()> {
    details(
        out,
        d,
        "warnings poisoning_check summary.utxos_scanned summary.has_more summary.total_value summary.spendable_value summary.estimated_consolidation_fee summary.net_recoverable_value flags_truncated",
    )?;
    writeln!(out, "Flagged outputs")?;
    table(
        out,
        &d["flagged_utxos"],
        "txid index value estimated_spend_cost classification do_not_cospend",
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn normalizes_transaction_ids() {
        assert_eq!(txid(&"AB".repeat(32)).unwrap(), "ab".repeat(32));
        assert!(txid(&"x".repeat(64)).is_err());
    }
}
