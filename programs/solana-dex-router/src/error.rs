use anchor_lang::prelude::*;

#[error_code]
pub enum RouterError {
    #[msg("Invalid route or hop amounts")]
    InvalidRoute,
    #[msg("Unexpected DEX program")]
    InvalidDex,
    #[msg("Invalid account list, token account, or pool relationship")]
    InvalidAccounts,
    #[msg("Input debit differs from the required input amount")]
    InputLimit,
    #[msg("Net output is zero or below the minimum")]
    OutputLimit,
    #[msg("Current slot exceeds the route's expired_slot")]
    RouteExpired,
}
