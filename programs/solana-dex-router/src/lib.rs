use anchor_lang::prelude::*;

#[cfg(not(target_os = "solana"))]
pub mod client;
pub mod error;
pub mod instructions;
mod meteora;
pub mod native;
mod orca;
mod raydium;

pub use error::RouterError;
pub use instructions::*;

declare_id!("DEr9QPu6U9CBbb1CezWr75fZhepqBbJLwK6SUh5wyb3z");

#[program]
pub mod solana_dex_router {
    use super::*;

    /// Spend exactly amount_in. Each hop consumes the preceding net credit.
    /// The route is valid through expired_slot, inclusive.
    pub fn swap_exact_in<'info>(
        ctx: Context<'info, Route<'info>>,
        hops: Vec<Hop>,
        amount_in: u64,
        min_out: u64,
        expired_slot: u64,
    ) -> Result<()> {
        require!(
            Clock::get()?.slot <= expired_slot,
            RouterError::RouteExpired
        );
        execute(ctx, &hops, amount_in, min_out)
    }
}
