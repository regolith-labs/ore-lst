use solana_program::pubkey;
use steel::Pubkey;

/// The seed of the vault account PDA.
pub const VAULT: &[u8] = b"vault";

/// Mint address of the stORE token.
pub const STORE_MINT_ADDRESS: Pubkey = pubkey!("storenSbvkfzircixnaosc5CbzNZVrHJ6S3EKrS1yqR");

/// Compute unit limit to request for [`crate::sdk::wrap`].
pub const WRAP_COMPUTE_UNITS: u32 = 400_000;

/// Compute unit limit to request for [`crate::sdk::unwrap`].
pub const UNWRAP_COMPUTE_UNITS: u32 = 400_000;

/// Compute unit limit to request for [`crate::sdk::compound`].
pub const COMPOUND_COMPUTE_UNITS: u32 = 250_000;
