use crate::native::orca::{
    AccountsType, RemainingAccountsInfo, RemainingAccountsSlice, SwapV2, SwapV2InstructionArgs,
};
use crate::{RouterError, Swap};
use anchor_lang::{prelude::*, solana_program::instruction::AccountMeta};

pub(crate) fn swap(s: &Swap<'_, '_>) -> Result<()> {
    let a = s.accounts;
    require!((15..=18).contains(&a.len()), RouterError::InvalidAccounts);
    // Whirlpool binds both user account mints to the pool. The router binds their direction.
    let a_to_b = a[7].key == s.input.key;
    let (input, output) = if a_to_b {
        (&a[7], &a[9])
    } else {
        (&a[9], &a[7])
    };
    s.check_user_accounts(&a[3], input, output)?;

    let accounts = SwapV2 {
        token_program_a: *a[0].key,
        token_program_b: *a[1].key,
        memo_program: *a[2].key,
        token_authority: *s.wallet.key,
        whirlpool: *a[4].key,
        token_mint_a: *a[5].key,
        token_mint_b: *a[6].key,
        token_owner_account_a: *a[7].key,
        token_vault_a: *a[8].key,
        token_owner_account_b: *a[9].key,
        token_vault_b: *a[10].key,
        tick_array0: *a[11].key,
        tick_array1: *a[12].key,
        tick_array2: *a[13].key,
        oracle: *a[14].key,
    };
    let extra: Vec<_> = a[15..]
        .iter()
        .map(|ai| AccountMeta::new(*ai.key, false))
        .collect();
    let args = SwapV2InstructionArgs {
        amount: s.amount_in,
        other_amount_threshold: s.min_out,
        sqrt_price_limit: 0,
        a_to_b,
        remaining_accounts_info: (!extra.is_empty()).then(|| RemainingAccountsInfo {
            slices: vec![RemainingAccountsSlice {
                accounts_type: AccountsType::SupplementalTickArrays,
                length: extra.len() as u8,
            }],
        }),
    };
    s.invoke(&accounts.instruction_with_remaining_accounts(args, &extra))
}
