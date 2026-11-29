//! Raydium's AMM v4 orderbook-free swap and CLMM SwapSingleV2 instruction interfaces.
//! Layouts follow raydium-amm program/src/instruction.rs (4651dd6) and
//! raydium-clmm programs/amm/src/instructions/swap_v2.rs (48d0262).
use anchor_lang::{
    prelude::{pubkey, Pubkey},
    solana_program::instruction::{AccountMeta, Instruction},
};
use anchor_spl::memo::ID as MEMO_ID;
use anchor_spl::token::ID as TOKEN_ID;
use anchor_spl::token_interface::ID as TOKEN_2022_ID;

pub const AMM: Pubkey = pubkey!("675kPX9MHTjS2zt1qfr1NYHuzeLXfQM9H24wFSUt1Mp8");
pub const CLMM: Pubkey = pubkey!("CAMMCzo5YL8w4VFF8KVHrK22GGUsp5VTaW7grrKgrWqK");

#[derive(Clone, Copy, Debug)]
pub struct AmmSwapAccounts {
    pub pool: Pubkey,
    pub authority: Pubkey,
    pub coin_vault: Pubkey,
    pub pc_vault: Pubkey,
    pub user_source: Pubkey,
    pub user_destination: Pubkey,
    pub user_owner: Pubkey,
}

pub fn swap_base_in_v2(
    accounts: AmmSwapAccounts,
    amount_in: u64,
    minimum_amount_out: u64,
) -> Instruction {
    Instruction {
        program_id: AMM,
        accounts: vec![
            AccountMeta::new_readonly(TOKEN_ID, false),
            AccountMeta::new(accounts.pool, false),
            AccountMeta::new_readonly(accounts.authority, false),
            AccountMeta::new(accounts.coin_vault, false),
            AccountMeta::new(accounts.pc_vault, false),
            AccountMeta::new(accounts.user_source, false),
            AccountMeta::new(accounts.user_destination, false),
            AccountMeta::new_readonly(accounts.user_owner, true),
        ],
        data: [
            &[16][..],
            &amount_in.to_le_bytes(),
            &minimum_amount_out.to_le_bytes(),
        ]
        .concat(),
    }
}

#[derive(Clone, Copy, Debug)]
pub struct SwapSingleV2 {
    pub payer: Pubkey,
    pub amm_config: Pubkey,
    pub pool_state: Pubkey,
    pub input_token_account: Pubkey,
    pub output_token_account: Pubkey,
    pub input_vault: Pubkey,
    pub output_vault: Pubkey,
    pub observation_state: Pubkey,
    pub input_vault_mint: Pubkey,
    pub output_vault_mint: Pubkey,
}

#[derive(Clone, Copy, Debug)]
pub struct SwapV2 {
    pub amount: u64,
    pub other_amount_threshold: u64,
    pub sqrt_price_limit_x64: u128,
}

pub fn tick_array_bitmap_address(pool: &Pubkey) -> Pubkey {
    Pubkey::find_program_address(&[b"pool_tick_array_bitmap_extension", pool.as_ref()], &CLMM).0
}

/// Pass tick arrays in swap traversal order, starting with the first initialized array.
pub fn swap_v2_instruction(
    pool: SwapSingleV2,
    bitmap: Option<Pubkey>,
    tick_arrays: impl IntoIterator<Item = Pubkey>,
    args: SwapV2,
) -> Instruction {
    let mut accounts = vec![
        AccountMeta::new_readonly(pool.payer, true),
        AccountMeta::new_readonly(pool.amm_config, false),
        AccountMeta::new(pool.pool_state, false),
        AccountMeta::new(pool.input_token_account, false),
        AccountMeta::new(pool.output_token_account, false),
        AccountMeta::new(pool.input_vault, false),
        AccountMeta::new(pool.output_vault, false),
        AccountMeta::new(pool.observation_state, false),
        AccountMeta::new_readonly(TOKEN_ID, false),
        AccountMeta::new_readonly(TOKEN_2022_ID, false),
        AccountMeta::new_readonly(MEMO_ID, false),
        AccountMeta::new_readonly(pool.input_vault_mint, false),
        AccountMeta::new_readonly(pool.output_vault_mint, false),
    ];
    if let Some(key) = bitmap {
        accounts.push(AccountMeta::new_readonly(key, false));
    }
    accounts.extend(
        tick_arrays
            .into_iter()
            .map(|key| AccountMeta::new(key, false)),
    );
    Instruction {
        program_id: CLMM,
        accounts,
        data: [
            &[43, 4, 237, 11, 26, 201, 30, 98][..], // global:swap_v2
            &args.amount.to_le_bytes(),
            &args.other_amount_threshold.to_le_bytes(),
            &args.sqrt_price_limit_x64.to_le_bytes(),
            &[1], // is_base_input
        ]
        .concat(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn amm_v2_native_encodings() {
        let [pool, authority, coin_vault, pc_vault, user_source, user_destination, user_owner] =
            std::array::from_fn(|_| Pubkey::new_unique());
        let accounts = AmmSwapAccounts {
            pool,
            authority,
            coin_vault,
            pc_vault,
            user_source,
            user_destination,
            user_owner,
        };
        let amount = 0x0807060504030201;
        let limit = 0x100f0e0d0c0b0a09;
        let ix = swap_base_in_v2(accounts, amount, limit);
        assert_eq!(
            ix.data,
            [16, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16]
        );
        assert_eq!(ix.program_id, AMM);
        let keys = [
            TOKEN_ID,
            pool,
            authority,
            coin_vault,
            pc_vault,
            user_source,
            user_destination,
            user_owner,
        ];
        for (i, (meta, key)) in ix.accounts.iter().zip(keys).enumerate() {
            assert_eq!(
                (meta.pubkey, meta.is_writable, meta.is_signer),
                (key, matches!(i, 1 | 3..=6), i == 7)
            );
        }
        assert_eq!(ix.accounts.len(), keys.len());
    }

    #[test]
    fn clmm_swap_v2_native_encodings() {
        let [payer, amm_config, pool_state, input_token_account, output_token_account, input_vault, output_vault, observation_state, input_vault_mint, output_vault_mint, bitmap, tick] =
            std::array::from_fn(|_| Pubkey::new_unique());
        let pool = SwapSingleV2 {
            payer,
            amm_config,
            pool_state,
            input_token_account,
            output_token_account,
            input_vault,
            output_vault,
            observation_state,
            input_vault_mint,
            output_vault_mint,
        };
        let args = SwapV2 {
            amount: 0x0807060504030201,
            other_amount_threshold: 0x100f0e0d0c0b0a09,
            sqrt_price_limit_x64: 0x42,
        };
        let ix = swap_v2_instruction(pool, Some(bitmap), [tick], args);
        let mut expected = vec![
            43, 4, 237, 11, 26, 201, 30, 98, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16,
            0x42,
        ];
        expected.extend([0; 15]);
        expected.push(1);
        assert_eq!(ix.data, expected);
        let keys = [
            payer,
            amm_config,
            pool_state,
            input_token_account,
            output_token_account,
            input_vault,
            output_vault,
            observation_state,
            TOKEN_ID,
            TOKEN_2022_ID,
            MEMO_ID,
            input_vault_mint,
            output_vault_mint,
            bitmap,
            tick,
        ];
        assert_eq!(ix.program_id, CLMM);
        assert_eq!(ix.accounts.len(), keys.len());
        for (i, (meta, key)) in ix.accounts.iter().zip(keys).enumerate() {
            assert_eq!(
                (meta.pubkey, meta.is_writable, meta.is_signer),
                (key, matches!(i, 2..=7 | 14), i == 0)
            );
        }
    }
}
