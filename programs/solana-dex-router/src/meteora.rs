use crate::{native::meteora::*, RouterError, Swap};
use anchor_lang::prelude::*;
use anchor_spl::token_interface::{
    self,
    spl_token_2022::{
        extension::{transfer_hook, StateWithExtensions},
        state::Mint,
    },
};

// These native instructions supply no transfer-hook account slices.
fn check_transfer_hooks<'info>(mints: [&AccountInfo<'info>; 2]) -> Result<()> {
    for mint in mints {
        if *mint.owner == token_interface::ID {
            let raw = mint.try_borrow_data()?;
            let state = StateWithExtensions::<Mint>::unpack(&raw)?;
            require!(
                transfer_hook::get_program_id(&state).is_none(),
                RouterError::InvalidAccounts
            );
        }
    }
    Ok(())
}

pub(crate) fn dlmm(s: &Swap<'_, '_>) -> Result<()> {
    let [pair, bitmap, x, y, input, output, mx, my, oracle, host, user, px, py, _memo, _event, _program, bins @ ..] =
        s.accounts
    else {
        return err!(RouterError::InvalidAccounts);
    };
    s.check_user_accounts(user, input, output)?;
    check_transfer_hooks([mx, my])?;
    // No host fee or hook account slices. DLMM traverses the supplied bin arrays.
    require!(host.key == &DLMM_ID, RouterError::InvalidAccounts);
    let accounts = DlmmSwapAccounts {
        lb_pair: *pair.key,
        bin_array_bitmap_extension: (*bitmap.key != DLMM_ID).then_some(*bitmap.key),
        reserve_x: *x.key,
        reserve_y: *y.key,
        user_token_in: *input.key,
        user_token_out: *output.key,
        token_x_mint: *mx.key,
        token_y_mint: *my.key,
        oracle: *oracle.key,
        host_fee_in: None,
        user: *user.key,
        token_x_program: *px.key,
        token_y_program: *py.key,
    };
    let bins = bins.iter().map(|bin| *bin.key);
    s.invoke(&accounts.swap2(s.amount_in, s.min_out, bins))
}

pub(crate) fn damm_v2(s: &Swap<'_, '_>) -> Result<()> {
    let [_auth, pool, input, output, x, y, mx, my, user, px, py, referral, _event, _program] =
        s.accounts
    else {
        return err!(RouterError::InvalidAccounts);
    };
    s.check_user_accounts(user, input, output)?;
    check_transfer_hooks([mx, my])?;
    // The native SwapCtx binds the two vaults to the pool and checks the vault mints.
    require!(referral.key == &DAMM_V2_ID, RouterError::InvalidAccounts);
    let accounts = DammSwapAccounts {
        pool: *pool.key,
        input_token_account: *input.key,
        output_token_account: *output.key,
        token_a_vault: *x.key,
        token_b_vault: *y.key,
        token_a_mint: *mx.key,
        token_b_mint: *my.key,
        payer: *user.key,
        token_a_program: *px.key,
        token_b_program: *py.key,
        referral_token_account: None,
    };
    s.invoke(&accounts.swap2(s.amount_in, s.min_out))
}
