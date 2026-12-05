//! Refuses input that looks like a private key or recovery phrase, before it
//! leaves the machine. Lookups only ever need public data (block heights and
//! hashes, transaction ids, addresses), so a secret is never sent anywhere.
//!
//! A bare 64-character hex string is not caught here: it is also what a
//! transaction id or block hash looks like.

use crate::error::{CliError, Result};

pub const WARNING: &str = "that looks like a private key or recovery phrase, so it wasn't \
                           looked up; never send one to any website or API";

const BASE58: &str = "123456789ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz";

/// Fails with a bad-input error (exit 2) if `input` looks like a secret.
pub fn refuse_secrets(input: &str) -> Result<()> {
    if looks_secret(input) {
        Err(CliError::BadInput(WARNING.into()))
    } else {
        Ok(())
    }
}

pub fn looks_secret(input: &str) -> bool {
    let s = input.trim();
    is_wif(s) || is_extended_private_key(s) || is_zcash_spending_key(s) || is_recovery_phrase(s)
}

fn is_base58(s: &str) -> bool {
    !s.is_empty() && s.chars().all(|c| BASE58.contains(c))
}

/// Wallet import format: 51 (uncompressed) or 52 (compressed) base58
/// characters. Addresses are 26–35, so the lengths never overlap.
/// Prefixes: Bitcoin and Zcash 5/K/L, Litecoin 6/T, Dogecoin 6/Q,
/// testnets 9/c.
fn is_wif(s: &str) -> bool {
    matches!(s.len(), 51 | 52)
        && is_base58(s)
        && s.starts_with(['5', 'K', 'L', '6', 'T', 'Q', '9', 'c'])
}

/// BIP32 extended private keys (xprv/yprv/zprv, testnet tprv/uprv/vprv,
/// Litecoin Ltpv, Dogecoin dgpv).
fn is_extended_private_key(s: &str) -> bool {
    const PREFIXES: [&str; 8] = [
        "xprv", "yprv", "zprv", "tprv", "uprv", "vprv", "Ltpv", "dgpv",
    ];
    s.len() >= 100 && is_base58(s) && PREFIXES.iter().any(|p| s.starts_with(p))
}

/// Zcash Sapling extended spending keys (bech32, `secret-extended-key-main1…`
/// or `-test1…`).
fn is_zcash_spending_key(s: &str) -> bool {
    s.to_ascii_lowercase().starts_with("secret-extended-key-")
}

/// 12 to 24 short lowercase words, the shape of a BIP39 recovery phrase.
/// Commas and numbering ("1. word 2. word", "1) word") are ignored.
fn is_recovery_phrase(s: &str) -> bool {
    let words: Vec<&str> = s
        .split(|c: char| c.is_whitespace() || c == ',')
        .map(|w| w.trim_start_matches(|c: char| c.is_ascii_digit() || c == '.' || c == ')'))
        .filter(|w| !w.is_empty())
        .collect();
    (12..=24).contains(&words.len())
        && words
            .iter()
            .all(|w| (3..=8).contains(&w.len()) && w.bytes().all(|b| b.is_ascii_lowercase()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catches_keys_and_phrases() {
        // Key-shaped sample strings (standard test vectors and made-up
        // examples); none controls any funds.
        assert!(looks_secret(
            "5HueCGU8rMjxEXxiPuD5BDku4MkFqeZyd4dZ1jvhTVqvbTLvyTJ"
        ));
        assert!(looks_secret(
            "KwDiBf89QgGbjEhKnhXJuH7LrciVrZi3qYjgd9M7rFU73sVHnoWn"
        ));
        assert!(looks_secret(
            "6KbBFk8U7sxzfajBnm1JJWqLvdcpd97K9Sf5GPgP2z8A1nR4GZ7"
        ));
        assert!(looks_secret(
            "xprv9s21ZrQH143K3QTDL4LXw2F7HEK3wJUD2nW2nRk4stbPy6cq3jPPqjiChkVvvNKmPGJxWUtg6LnF5kejMRNNU3TGtRBeJgk33yuGBxrMPHi"
        ));
        assert!(looks_secret(
            "abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon about"
        ));
        assert!(looks_secret(
            "abandon, abandon, abandon, abandon, abandon, abandon, abandon, abandon, abandon, abandon, abandon, about"
        ));
        assert!(looks_secret(
            "1. abandon 2. abandon 3. abandon 4. abandon 5. abandon 6. abandon 7. abandon 8. abandon 9. abandon 10. abandon 11. abandon 12. about"
        ));
        assert!(looks_secret(
            "1)abandon 2)abandon 3)abandon 4)abandon 5)abandon 6)abandon 7)abandon 8)abandon 9)abandon 10)abandon 11)abandon 12)about"
        ));
        assert!(looks_secret(
            "secret-extended-key-main1qwerty0000000000000000000000000000000000000000000000000000"
        ));
    }

    #[test]
    fn lets_public_data_through() {
        for public in [
            "bc1qxy2kgdygjrsqtzq2n0yrf2493p83kkfjhx0wlh",
            "1A1zP1eP5QGefi2DMPTfTL5SLmv7DivfNa",
            "34xp4vRoCGJym3xR7yCVPFHoCNxv4Twseo",
            "LQTpS3VaYTjCr4s9Y1t5zbeY26zevf7Fb3",
            "ltc1qg82tmpp0lnwnkd0rp9jm8dsgvhtz3wvzkzyl0k",
            "DH5yaieqoZN36fDVciNyRueRGvGLR3mr7L",
            "t1Rv4exT7bqhZqi2j7xz8bUHDMxwosrjADU",
            "2c916c8046224e19f865f288ebc9870fc75f93b5144595b7ec270b31e4863e7f",
            "6389673",
            "latest",
            "what is the bitcoin supply",
            "zs1z7rejlpsa98s2rrrfkwmaxu53e4ue0ulcrw0h4x5g8jl04tak0d3mm47vdtahatqrlkngh9sly",
            "ltcmweb1qq0yq03ewm830ugmkkvrvjmyyeslcpwk8ayd7k27qx63sryy6kx3ksqm3k6jd24ld3r5dp5lzx7rm7uyxfujf8sn7v4nlxeqwrcq6k6xxwqdc6tl3",
            "1, 2, 3",
        ] {
            assert!(!looks_secret(public), "{public}");
        }
    }
}
