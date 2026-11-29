use crate::native::raydium::*;
use crate::{RouterError, Swap};
use anchor_lang::prelude::*;

pub(crate) fn amm(s: &Swap<'_, '_>) -> Result<()> {
    let [_, pool, authority, coin, pc, input, output, wallet] = s.accounts else {
        return err!(RouterError::InvalidAccounts);
    };
    s.check_user_accounts(wallet, input, output)?;
    let accounts = AmmSwapAccounts {
        pool: *pool.key,
        authority: *authority.key,
        coin_vault: *coin.key,
        pc_vault: *pc.key,
        user_source: *input.key,
        user_destination: *output.key,
        user_owner: *wallet.key,
    };
    s.invoke(&swap_base_in_v2(accounts, s.amount_in, s.min_out))
}

pub(crate) fn clmm(s: &Swap<'_, '_>) -> Result<()> {
    let [payer, config, pool, input, output, vault_in, vault_out, oracle, _, _, _, mint_in, mint_out, tail @ ..] =
        s.accounts
    else {
        return err!(RouterError::InvalidAccounts);
    };
    s.check_user_accounts(payer, input, output)?;
    let accounts = SwapSingleV2 {
        payer: *payer.key,
        amm_config: *config.key,
        pool_state: *pool.key,
        input_token_account: *input.key,
        output_token_account: *output.key,
        input_vault: *vault_in.key,
        output_vault: *vault_out.key,
        observation_state: *oracle.key,
        input_vault_mint: *mint_in.key,
        output_vault_mint: *mint_out.key,
    };
    let bitmap = tick_array_bitmap_address(pool.key);
    let (bitmap, ticks) = match tail.split_first() {
        Some((first, rest)) if *first.key == bitmap => (Some(bitmap), rest),
        _ => (None, tail),
    };
    // The native parser can stop before the end. Only CLMM-owned accounts may
    // occupy these writable slots, and none may alias the CPI signer.
    require!(
        !ticks.is_empty()
            && ticks
                .iter()
                .all(|tick| tick.owner == &CLMM && tick.key != payer.key),
        RouterError::InvalidAccounts
    );
    s.invoke(&swap_v2_instruction(
        accounts,
        bitmap,
        ticks.iter().map(|ai| *ai.key),
        SwapV2 {
            amount: s.amount_in,
            other_amount_threshold: s.min_out,
            sqrt_price_limit_x64: 0,
        },
    ))
}
