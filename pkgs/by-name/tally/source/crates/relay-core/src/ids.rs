//! Identifier and digest helpers.
use rand::{RngCore, SeedableRng};
use sha2::{Digest, Sha256};
use std::cell::RefCell;

thread_local! {
    /// Deterministic ID source for journal replay (production, design §3.11).
    /// When seeded, every identifier drawn during one journaled apply comes from a
    /// seeded RNG, so replaying the same journal record reproduces the same IDs,
    /// nonces and credentials bit-for-bit. Unseeded (prototype/tests): OS entropy.
    static SEEDED: RefCell<Option<rand::rngs::StdRng>> = const { RefCell::new(None) };
}

/// Seed the deterministic ID source from arbitrary material (the journal record).
pub fn seed_ids(material: &[u8]) {
    let digest = Sha256::digest(material);
    let mut seed = [0u8; 32];
    seed.copy_from_slice(&digest);
    SEEDED.with(|s| *s.borrow_mut() = Some(rand::rngs::StdRng::from_seed(seed)));
}

/// Return to OS entropy (prototype and test paths).
pub fn unseed_ids() {
    SEEDED.with(|s| *s.borrow_mut() = None);
}

fn fill(buf: &mut [u8]) {
    let seeded = SEEDED.with(|s| {
        if let Some(rng) = s.borrow_mut().as_mut() {
            rng.fill_bytes(buf);
            true
        } else {
            false
        }
    });
    if !seeded {
        rand::thread_rng().fill_bytes(buf);
    }
}

/// Lower-case hex SHA-256 of exactly the given bytes.
pub fn sha256_hex(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

/// `n` random bytes rendered as hex.
pub fn random_hex(n: usize) -> String {
    let mut buf = vec![0u8; n];
    fill(&mut buf);
    hex::encode(buf)
}

/// A globally unique identifier with a readable prefix (e.g. `gr_3fa2…`).
/// Display aliases such as `G-0007` are separate (design §3.10).
pub fn new_id(prefix: &str) -> String {
    format!("{prefix}_{}", random_hex(10))
}

/// First 12 hex characters of a digest, for compact display.
pub fn short(d: &str) -> &str {
    &d[..d.len().min(12)]
}
