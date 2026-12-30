//! Account-scoped collections of public addresses.
use std::io::Write;

use clap::{Args, Subcommand};
use serde_json::json;

use crate::api::Api;
use crate::cli::HistoryFilters;
use crate::commands::{details, history_query, options, print_json, table};
use crate::error::Result;
use crate::network::Network;
use crate::{sanitize, secret, security};

#[derive(Debug, Args)]
pub struct Page {
    #[arg(value_parser = name)]
    bucket: String,
    /// Page number, starting at 1
    #[arg(long, value_parser = clap::value_parser!(u32).range(1..=999_999))]
    page: Option<u32>,
}

#[derive(Debug, Args)]
pub struct Members {
    #[arg(value_parser = name)]
    bucket: String,
    /// Up to 1,000 addresses, or - for one per line from stdin
    #[arg(required = true)]
    addresses: Vec<String>,
}

pub fn name(s: &str) -> std::result::Result<String, String> {
    if (1..=64).contains(&s.len())
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
    {
        Ok(s.to_owned())
    } else {
        Err("expected 1–64 letters, digits, underscores or hyphens".into())
    }
}

#[derive(Debug, Subcommand)]
pub enum Buckets {
    /// List buckets in this account
    List,
    /// Network, membership count and version
    Get {
        #[arg(value_parser = name)]
        bucket: String,
    },
    /// Create an empty bucket
    Create {
        #[arg(ignore_case = true)]
        network: Network,
        #[arg(value_parser = name)]
        name: String,
    },
    /// Delete a bucket from this account
    Delete {
        #[arg(value_parser = name)]
        bucket: String,
    },
    /// Members and balances
    Addresses(Page),
    /// Add public addresses
    AddAddresses(Members),
    /// Stop counting these addresses
    RemoveAddresses(Members),
    /// Current balance or confirmed balance at a block or time
    Balance {
        #[arg(value_parser = name)]
        bucket: String,
        #[arg(long, group = "at")]
        height: Option<u64>,
        /// Unix seconds, UTC date (end of day) or RFC 3339
        #[arg(long, group = "at")]
        time: Option<String>,
        /// Include each address's historical balance
        #[arg(long, requires = "at")]
        members: bool,
    },
    /// Totals and activity
    Summary {
        #[arg(value_parser = name)]
        bucket: String,
    },
    /// Merged transaction history
    Transactions {
        #[arg(value_parser = name)]
        bucket: String,
        #[command(flatten)]
        filters: HistoryFilters,
    },
    /// Spendable outputs
    #[command(visible_aliases = ["utxos", "unspent"])]
    UnspentOutputs(Page),
    /// Mainnet public-key visibility summary
    Exposure {
        #[arg(value_parser = name)]
        bucket: String,
        #[arg(long, value_parser = clap::value_parser!(u32).range(1..=500))]
        limit: Option<u32>,
    },
    /// Spend costs and recoverable value
    #[command(visible_alias = "hygiene")]
    UtxoHygiene {
        #[arg(value_parser = name)]
        bucket: String,
        #[arg(long, value_parser = clap::value_parser!(u32).range(1..=100))]
        limit: Option<u32>,
    },
}

impl Buckets {
    pub fn run(
        self,
        api: &Api,
        currency: Option<&str>,
        json: bool,
        out: &mut dyn Write,
    ) -> Result<()> {
        let members = match &self {
            Self::AddAddresses(m) | Self::RemoveAddresses(m) => {
                Some(json!({"addresses":secret::public_list(&m.addresses,1000)?}))
            }
            _ => None,
        };
        api.require_key("buckets")?;
        let paged = |bucket: &str, resource: &str, page: Option<u32>, query: &[(&str, String)]| {
            if let Some(n) = page {
                api.get(&["buckets", bucket, resource, &n.to_string()], query)
            } else {
                api.get(&["buckets", bucket, resource], query)
            }
        };
        let env = match &self {
            Self::List => api.get(&["buckets"], &[])?,
            Self::Get { bucket } => api.get(&["buckets", bucket], &[])?,
            Self::Create { network, name } => api.post_json(
                &["buckets"],
                Some(&json!({"network":network.code(),"name":name})),
                false,
            )?,
            Self::Delete { bucket } => api.delete_json(&["buckets", bucket], None)?,
            Self::AddAddresses(m) => api.post_json(
                &["buckets", &m.bucket, "addresses"],
                members.as_ref(),
                false,
            )?,
            Self::RemoveAddresses(m) => {
                api.delete_json(&["buckets", &m.bucket, "addresses"], members.as_ref())?
            }
            Self::Addresses(p) => paged(&p.bucket, "addresses", p.page, &[])?,
            Self::UnspentOutputs(p) => paged(&p.bucket, "unspent_outputs", p.page, &[])?,
            Self::Balance {
                bucket,
                height,
                time,
                members,
            } => api.get(
                &["buckets", bucket, "balance"],
                &options([
                    ("height", height.map(|n| n.to_string())),
                    ("time", time.clone()),
                    ("members", members.then(|| "true".into())),
                ]),
            )?,
            Self::Summary { bucket } => api.get(&["buckets", bucket, "summary"], &[])?,
            Self::Transactions { bucket, filters } => {
                let mut query = options([("currency", currency.map(str::to_owned))]);
                query.extend(history_query(filters)?);
                if filters.csv {
                    let raw = api.get_csv(&["buckets", bucket, "transactions"], &query)?;
                    out.write_all(&raw.body)?;
                    if let Some(next) = raw
                        .headers
                        .get("x-next-cursor")
                        .and_then(|v| v.to_str().ok())
                        .filter(|s| !s.is_empty())
                    {
                        eprintln!("sochain: more rows with --cursor {}", sanitize::clean(next));
                    }
                    return Ok(());
                }
                paged(bucket, "transactions", filters.page, &query)?
            }
            Self::Exposure { bucket, limit } | Self::UtxoHygiene { bucket, limit } => {
                let resource = if matches!(self, Self::Exposure { .. }) {
                    "exposure"
                } else {
                    "utxo_hygiene"
                };
                api.get(
                    &["buckets", bucket, resource],
                    &options([("limit", limit.map(|n| n.to_string()))]),
                )?
            }
        };
        if json {
            return print_json(out, &env);
        }
        let d = &env["data"];
        details(
            out,
            d,
            "bucket network version num_addresses tip_height page total",
        )?;
        match self {
            Self::List => table(
                out,
                &d["buckets"],
                "bucket network num_addresses version created modified",
            )?,
            Self::Get { .. } | Self::Create { .. } => details(out, d, "created modified")?,
            Self::Delete { .. } => details(out, d, "deleted")?,
            Self::AddAddresses(_) => {
                details(out, d, "added already_member")?;
                if d["rejected"].as_array().is_some_and(|a| !a.is_empty()) {
                    writeln!(out, "Rejected addresses")?;
                    table(out, &d["rejected"], "address reason error")?;
                }
            }
            Self::RemoveAddresses(_) => details(out, d, "removed not_member")?,
            Self::Addresses(_) => table(
                out,
                &d["addresses"],
                "address confirmed unconfirmed tx_count unconfirmed_tx_count",
            )?,
            Self::Balance { .. } => {
                details(
                    out,
                    d,
                    "height time block_hash confirmed unconfirmed funded_addresses",
                )?;
                table(out, &d["members"], "address confirmed")?;
            }
            Self::Summary { .. } => details(
                out,
                d,
                "confirmed_balance unconfirmed_balance confirmed_received confirmed_sent funded_addresses txs_total txs_sent txs_received unconfirmed_txs first_active last_active",
            )?,
            Self::Transactions { .. } => {
                if d["reorged"] == true {
                    writeln!(out, "The chain reorganized. Rows may repeat.")?;
                }
                table(
                    out,
                    &d["transactions"],
                    "time block.height hash value_received value_sent balance_change price.value price.currency",
                )?;
            }
            Self::UnspentOutputs(_) => {
                table(out, &d["outputs"], "hash index address value block.height")?
            }
            Self::Exposure { .. } => {
                details(out, d, "as_of summary")?;
                table(
                    out,
                    &d["exposed_funded"],
                    "address status script_type balance",
                )?;
            }
            Self::UtxoHygiene { .. } => {
                details(out, d, "as_of verdict")?;
                security::hygiene(out, d)?;
            }
        }
        details(out, d, "next_cursor")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn validates_bucket_names() {
        assert!(name("Cold_Storage-1").is_ok());
        for bad in ["", "..", "a/b", &"a".repeat(65)] {
            assert!(name(bad).is_err());
        }
    }
}
