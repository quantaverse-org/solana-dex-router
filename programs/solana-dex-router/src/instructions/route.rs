use crate::{meteora, orca, raydium, RouterError};
use anchor_lang::{
    prelude::*,
    solana_program::{instruction::Instruction, program::invoke, program_pack::Pack},
};
use anchor_spl::token_interface::{
    self, spl_token_2022::state::Account as SplAccount, TokenAccount,
};

#[derive(Accounts)]
pub struct Route<'info> {
    pub wallet: Signer<'info>,
}

#[derive(AnchorSerialize, AnchorDeserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dex {
    RaydiumAmm,
    RaydiumClmm,
    OrcaWhirlpool,
    MeteoraDlmm,
    MeteoraDammV2,
}

#[derive(AnchorSerialize, AnchorDeserialize, Clone, Copy, Debug)]
pub struct Hop {
    pub dex: Dex,
    /// Number of native CPI accounts, excluding the leading executable account.
    pub account_count: u8,
}

fn token(ai: &AccountInfo) -> Result<TokenAccount> {
    let data = ai.try_borrow_data()?;
    require!(
        TokenAccount::owners().contains(ai.owner)
            && (*ai.owner == token_interface::ID || data.len() == SplAccount::LEN),
        RouterError::InvalidAccounts
    );
    TokenAccount::try_deserialize(&mut &data[..])
}

pub(crate) struct Swap<'a, 'info> {
    pub accounts: &'a [AccountInfo<'info>],
    pub program: &'a AccountInfo<'info>,
    pub wallet: &'a AccountInfo<'info>,
    pub input: &'a AccountInfo<'info>,
    pub output: &'a AccountInfo<'info>,
    pub amount_in: u64,
    pub min_out: u64,
}

impl Swap<'_, '_> {
    pub(crate) fn check_user_accounts(
        &self,
        wallet: &AccountInfo,
        input: &AccountInfo,
        output: &AccountInfo,
    ) -> Result<()> {
        require!(
            wallet.key == self.wallet.key
                && input.key == self.input.key
                && output.key == self.output.key,
            RouterError::InvalidAccounts
        );
        Ok(())
    }

    pub(crate) fn invoke(&self, ix: &Instruction) -> Result<()> {
        // Each native builder fixes its program ID and swap instruction.
        require_keys_eq!(*self.program.key, ix.program_id, RouterError::InvalidDex);
        invoke(ix, self.accounts)?;
        Ok(())
    }
}

pub(crate) fn execute<'info>(
    ctx: Context<'info, Route<'info>>,
    hops: &[Hop],
    mut amount_in: u64,
    min_out: u64,
) -> Result<()> {
    require!(!hops.is_empty() && amount_in > 0, RouterError::InvalidRoute);
    // The same AccountInfo is the output of hop i and input of hop i+1.
    let (path, mut groups) = ctx
        .remaining_accounts
        .split_at_checked(hops.len() + 1)
        .ok_or(RouterError::InvalidAccounts)?;
    let wallet = ctx.accounts.wallet.to_account_info();
    for (i, hop) in hops.iter().enumerate() {
        let (group, rest) = groups
            .split_at_checked(1 + usize::from(hop.account_count))
            .ok_or(RouterError::InvalidAccounts)?;
        groups = rest;
        let (program, accounts) = group.split_first().ok_or(RouterError::InvalidAccounts)?;
        let (input, output) = (&path[i], &path[i + 1]);
        let before_in = token(input)?;
        let before_out = token(output)?;
        require!(
            before_in.mint != before_out.mint
                && before_in.owner == *wallet.key
                && before_out.owner == *wallet.key,
            RouterError::InvalidAccounts
        );
        let swap = Swap {
            accounts,
            program,
            wallet: &wallet,
            input,
            output,
            amount_in,
            min_out: if i + 1 == hops.len() { min_out } else { 1 },
        };
        match hop.dex {
            Dex::RaydiumAmm => raydium::amm(&swap),
            Dex::RaydiumClmm => raydium::clmm(&swap),
            Dex::OrcaWhirlpool => orca::swap(&swap),
            Dex::MeteoraDlmm => meteora::dlmm(&swap),
            Dex::MeteoraDammV2 => meteora::damm_v2(&swap),
        }?;
        let spent = before_in
            .amount
            .checked_sub(token(input)?.amount)
            .ok_or(RouterError::InputLimit)?;
        let received = token(output)?
            .amount
            .checked_sub(before_out.amount)
            .ok_or(RouterError::OutputLimit)?;
        require_eq!(spent, amount_in, RouterError::InputLimit);
        require!(
            received > 0 && received >= swap.min_out,
            RouterError::OutputLimit
        );
        amount_in = received;
    }
    require!(groups.is_empty(), RouterError::InvalidAccounts);
    Ok(())
}
