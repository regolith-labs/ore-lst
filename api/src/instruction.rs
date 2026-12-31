use steel::*;

/// Instruction discriminators for the ORE LST program.
#[repr(u8)]
#[derive(Clone, Copy, Debug, Eq, PartialEq, TryFromPrimitive)]
pub enum OreLstInstruction {
    /// Creates the stORE metadata, the vault, its ORE token account and its stake account.
    Init = 0,

    /// Claims staking rewards and re-stakes them to compound yield.
    Compound = 1,

    /// Burns stORE tokens to withdraw the underlying staked ORE.
    Unwrap = 2,

    /// Deposits ORE into the vault and mints stORE tokens.
    Wrap = 3,
}

/// Instruction data for [`OreLstInstruction::Init`].
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct Init {}

/// Instruction data for [`OreLstInstruction::Compound`].
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct Compound {}

/// Instruction data for [`OreLstInstruction::Unwrap`].
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct Unwrap {
    /// Maximum stORE to burn, as little-endian bytes. Capped at the signer's stORE balance.
    pub amount: [u8; 8],
}

/// Instruction data for [`OreLstInstruction::Wrap`].
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct Wrap {
    /// Maximum ORE to deposit, as little-endian bytes. Capped at the signer's ORE balance.
    pub amount: [u8; 8],
}

instruction!(OreLstInstruction, Init);
instruction!(OreLstInstruction, Compound);
instruction!(OreLstInstruction, Unwrap);
instruction!(OreLstInstruction, Wrap);
