use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{fs, path::Path};

pub(super) fn load_json(report: &Path, sidecar: &Path, limit: usize) -> Result<(Value, String), &'static str> {
    let bytes = fs::read(report).map_err(|_| "evidence report missing")?;
    if bytes.is_empty() || bytes.len() > limit {
        return Err("evidence report bounds rejected");
    }
    let digest = format!("{:x}", Sha256::digest(&bytes));
    let claimed = fs::read_to_string(sidecar).map_err(|_| "evidence sidecar missing")?;
    if claimed.trim() != digest {
        return Err("evidence sidecar mismatch");
    }
    let value = serde_json::from_slice(&bytes).map_err(|_| "evidence JSON invalid")?;
    Ok((value, digest))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use uuid::Uuid;

    #[test]
    fn evidence_loader_rejects_status_claim_without_matching_bytes_and_sidecar() {
        let root = std::env::temp_dir().join(format!("dakzo-evidence-{}", Uuid::new_v4()));
        fs::create_dir(&root).unwrap();
        let report = root.join("report.json");
        let sidecar = root.join("report.sha256");
        fs::write(&report, br#"{"status":"ROLLED_BACK_VERIFIED","proposal_sha256":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"}"#).unwrap();
        fs::write(&sidecar, b"0000000000000000000000000000000000000000000000000000000000000000").unwrap();
        assert!(load_json(&report, &sidecar, 4096).is_err());
    }
}
