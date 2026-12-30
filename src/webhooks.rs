//! Webhook account operations. Only creation reveals a signing secret in text.
use std::io::Write;

use clap::{Args, Subcommand};
use serde_json::{Value, json};

use crate::api::Api;
use crate::commands::{details, options, print_json, table};
use crate::error::{CliError, Result};
use crate::network::Network;
use crate::{buckets, secret, security};

pub const EVENTS: [&str; 11] = [
    "address.transaction",
    "address.poisoning",
    "address.key_exposed",
    "transaction.confirmation",
    "block.new",
    "fees.below",
    "fees.above",
    "metric.crossed",
    "signal.state_changed",
    "anomaly.triggered",
    "mining.concentration",
];

#[derive(Debug, Args)]
pub struct Settings {
    #[arg(long)]
    label: Option<String>,
    /// Comma-separated confirmation counts
    #[arg(long, value_delimiter = ',', value_parser = clap::value_parser!(u8).range(0..=100))]
    notify_at: Vec<u8>,
    /// Fee rate to cross
    #[arg(long)]
    threshold: Option<f64>,
    /// Analytics rule as a JSON object
    #[arg(long)]
    rule: Option<String>,
}

#[derive(Debug, Args)]
pub struct Create {
    #[arg(long = "type", value_parser = EVENTS)]
    event: String,
    /// Public HTTPS endpoint
    #[arg(long)]
    url: String,
    #[arg(long, ignore_case = true, required_unless_present = "bucket")]
    network: Option<Network>,
    #[arg(long, value_parser = buckets::name, conflicts_with = "addresses")]
    bucket: Option<String>,
    /// Public addresses, comma or space separated, or - for stdin
    #[arg(long, num_args = 1.., conflicts_with = "transactions")]
    addresses: Vec<String>,
    /// Transaction IDs, comma or space separated, or - for stdin
    #[arg(long, num_args = 1.., conflicts_with = "bucket")]
    transactions: Vec<String>,
    #[command(flatten)]
    settings: Settings,
}

#[derive(Debug, Args)]
pub struct Addresses {
    id: String,
    /// Up to 1,000 addresses, or - for stdin
    #[arg(required = true)]
    addresses: Vec<String>,
}

#[derive(Debug, Subcommand)]
pub enum Webhooks {
    /// List webhooks without signing secrets in text mode
    List {
        #[arg(long, value_parser = clap::value_parser!(u32).range(1..=500))]
        limit: Option<u32>,
        #[arg(long)]
        cursor: Option<String>,
    },
    /// Show one webhook (raw JSON can include a secret)
    Get { id: String },
    /// Register a webhook. Requires --url. Store the returned secret securely.
    Create(Create),
    /// Change only the supplied fields
    Update {
        id: String,
        /// New public HTTPS endpoint
        #[arg(long)]
        url: Option<String>,
        #[arg(long, value_parser = ["active", "paused"])]
        status: Option<String>,
        #[command(flatten)]
        settings: Settings,
    },
    /// Delete this webhook
    Delete { id: String },
    /// Send a verification challenge to the endpoint
    Verify { id: String },
    /// Queue a signed test event
    Test { id: String },
    /// Show recent delivery attempts
    Deliveries { id: String },
    /// Watch more addresses
    AddAddresses(Addresses),
    /// Stop watching addresses
    RemoveAddresses(Addresses),
    /// Track more transaction IDs
    AddTransactions {
        id: String,
        /// Up to 1,000 transaction IDs, or - for stdin
        #[arg(required = true)]
        transactions: Vec<String>,
    },
}

fn transaction_list(inputs: &[String]) -> Result<Vec<String>> {
    secret::public_list(inputs, 1000)?
        .iter()
        .map(|s| security::txid(s))
        .collect()
}

fn check_rule(value: &Value) -> Result<()> {
    match value {
        Value::String(s) => secret::refuse_secrets(s)?,
        Value::Array(items) => {
            for item in items {
                check_rule(item)?;
            }
        }
        Value::Object(fields) => {
            for (key, v) in fields {
                secret::refuse_secrets(key)?;
                check_rule(v)?;
            }
        }
        _ => {}
    }
    Ok(())
}

impl Settings {
    fn body(&self, url: Option<&str>) -> Result<Value> {
        let mut body = json!({});
        if let Some(url) = url {
            if !reqwest::Url::parse(url)
                .is_ok_and(|u| u.scheme() == "https" && u.host_str().is_some())
            {
                return Err(CliError::BadInput(
                    "--url expects a public HTTPS URL".into(),
                ));
            }
            body["url"] = json!(url);
        }
        if let Some(label) = &self.label {
            secret::refuse_secrets(label)?;
            body["label"] = json!(label);
        }
        if !self.notify_at.is_empty() {
            body["notify_at"] = json!(self.notify_at);
        }
        if let Some(threshold) = self.threshold {
            if !threshold.is_finite() || threshold <= 0.0 {
                return Err(CliError::BadInput(
                    "--threshold must be positive and finite".into(),
                ));
            }
            body["threshold"] = json!(threshold);
        }
        if let Some(rule) = &self.rule {
            let rule = serde_json::from_str::<Value>(rule)
                .ok()
                .filter(Value::is_object)
                .ok_or_else(|| CliError::BadInput("--rule expects a JSON object".into()))?;
            check_rule(&rule)?;
            body["rule"] = rule;
        }
        Ok(body)
    }
}

impl Create {
    fn body(&self) -> Result<Value> {
        let mut body = self.settings.body(Some(&self.url))?;
        if !self.addresses.is_empty() {
            body["addresses"] = json!(secret::public_list(&self.addresses, 1000)?);
        }
        if !self.transactions.is_empty() {
            body["transactions"] = json!(transaction_list(&self.transactions)?);
        }
        if self.event == "transaction.confirmation" && self.settings.notify_at.contains(&0) {
            return Err(CliError::BadInput(
                "transaction.confirmation counts start at 1".into(),
            ));
        }
        body["type"] = json!(self.event);
        if let Some(network) = self.network {
            body["network"] = json!(network.code());
        }
        if let Some(bucket) = &self.bucket {
            body["bucket"] = json!(bucket);
        }
        Ok(body)
    }
}

impl Webhooks {
    pub fn run(self, api: &Api, json: bool, out: &mut dyn Write) -> Result<()> {
        let body = match &self {
            Self::Create(args) => Some(args.body()?),
            Self::Update {
                settings,
                status,
                url,
                ..
            } => {
                let mut body = settings.body(url.as_deref())?;
                if let Some(status) = status {
                    body["status"] = json!(status);
                }
                if body == json!({}) {
                    return Err(CliError::BadInput(
                        "provide at least one field to update".into(),
                    ));
                }
                Some(body)
            }
            Self::AddAddresses(args) | Self::RemoveAddresses(args) => {
                Some(json!({"addresses":secret::public_list(&args.addresses,1000)?}))
            }
            Self::AddTransactions { transactions, .. } => {
                Some(json!({"transactions":transaction_list(transactions)?}))
            }
            _ => None,
        };
        api.require_key("webhooks")?;
        let env = match &self {
            Self::List { limit, cursor } => api.get(
                &["webhooks"],
                &options([
                    ("limit", limit.map(|n| n.to_string())),
                    ("cursor", cursor.clone()),
                ]),
            )?,
            Self::Get { id } => api.get(&["webhooks", id], &[])?,
            Self::Create(_) => api.post_json(&["webhooks"], body.as_ref(), false)?,
            Self::Update { id, .. } => {
                api.patch_json(&["webhooks", id], body.as_ref().expect("update body"))?
            }
            Self::Delete { id } => api.delete_json(&["webhooks", id], None)?,
            Self::Verify { id } => api.post_json(&["webhooks", id, "verify"], None, false)?,
            Self::Test { id } => api.post_json(&["webhooks", id, "test"], None, false)?,
            Self::Deliveries { id } => api.get(&["webhooks", id, "deliveries"], &[])?,
            Self::AddAddresses(a) => {
                api.post_json(&["webhooks", &a.id, "addresses"], body.as_ref(), false)?
            }
            Self::RemoveAddresses(a) => {
                api.delete_json(&["webhooks", &a.id, "addresses"], body.as_ref())?
            }
            Self::AddTransactions { id, .. } => {
                api.post_json(&["webhooks", id, "transactions"], body.as_ref(), false)?
            }
        };
        if json {
            return print_json(out, &env);
        }
        let d = &env["data"];
        match self {
            Self::List { .. } => {
                table(
                    out,
                    &d["webhooks"],
                    "id network type status verified label bucket",
                )?;
                details(out, d, "next_cursor")?;
            }
            Self::Deliveries { .. } => {
                details(out, d, "id")?;
                table(
                    out,
                    &d["deliveries"],
                    "id event type status status_code http_status attempts created delivered_at error",
                )?;
            }
            _ => {
                details(
                    out,
                    d,
                    "id network type status verified verify_error label url bucket notify_at threshold rule num_addresses num_transactions created last_event_at failing_since queued deleted added removed",
                )?;
                if let (Self::Create(_), Some(secret)) = (&self, d["secret"].as_str()) {
                    writeln!(out, "Webhook signing secret (save securely): {secret}")?;
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_secrets_inside_rules() {
        assert!(
            check_rule(&json!({"nested":[{"field":"secret-extended-key-test1sample"}]})).is_err()
        );
    }
}
