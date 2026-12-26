use crate::error::{Error, Result};

/// `N` bytes of OS randomness.
pub fn bytes<const N: usize>() -> Result<[u8; N]> {
    let mut bytes = [0u8; N];
    getrandom::fill(&mut bytes).map_err(|error| Error::Secret(error.to_string()))?;
    Ok(bytes)
}

/// A hex string built from `N` bytes of OS randomness.
pub fn hex<const N: usize>() -> Result<String> {
    Ok(bytes::<N>()?
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect())
}
