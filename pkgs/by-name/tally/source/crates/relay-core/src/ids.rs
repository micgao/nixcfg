use rand::{RngCore, SeedableRng};
use sha2::{Digest, Sha256};
use std::cell::RefCell;

thread_local! {
    static SEEDED: RefCell<Option<rand::rngs::StdRng>> = const { RefCell::new(None) };
}

pub fn seed_ids(material: &[u8]) {
    let digest = Sha256::digest(material);
    let mut seed = [0u8; 32];
    seed.copy_from_slice(&digest);
    SEEDED.with(|s| *s.borrow_mut() = Some(rand::rngs::StdRng::from_seed(seed)));
}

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

pub fn sha256_hex(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

pub fn random_hex(n: usize) -> String {
    let mut buf = vec![0u8; n];
    fill(&mut buf);
    hex::encode(buf)
}

pub fn new_id(prefix: &str) -> String {
    format!("{prefix}_{}", random_hex(10))
}

pub fn short(d: &str) -> &str {
    &d[..d.len().min(12)]
}
