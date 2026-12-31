use solana_program::pubkey;
use steel::Pubkey;

/// The seed of the vault account PDA.
pub const VAULT: &[u8] = b"vault";

/// Mint address of the stORE token.
pub const STORE_MINT_ADDRESS: Pubkey = pubkey!("storenSbvkfzircixnaosc5CbzNZVrHJ6S3EKrS1yqR");

/// Compute unit limit to request for [`crate::sdk::wrap`]. Measured peak is 380_000.
pub const WRAP_COMPUTE_UNITS: u32 = 400_000;

/// Compute unit limit to request for [`crate::sdk::unwrap`]. Measured peak is 378_000.
pub const UNWRAP_COMPUTE_UNITS: u32 = 400_000;

/// Compute unit limit to request for [`crate::sdk::compound`]. Measured cost is 229_000.
pub const COMPOUND_COMPUTE_UNITS: u32 = 250_000;
