//! Swap instruction builders for Meteora DLMM and DAMM v2.
//! DLMM IDL 81208b5 and cp-amm SwapCtx / SwapParameters2 at 18936b1.
use anchor_lang::{prelude::*, solana_program::instruction::Instruction};

pub const DLMM_ID: Pubkey = pubkey!("LBUZKhRxPF3XUpBCjp4YzTKgLccjZhTSDM9YuVaPwxo");
pub const DAMM_V2_ID: Pubkey = pubkey!("cpamdpZCGKUy5JxQXB4dcpGPiikHawvSWAd6mEn1sGG");
pub const DLMM_EVENT_AUTHORITY: Pubkey = pubkey!("D1ZN9Wj1fRSUQfCjhvnu1hqDMT7hzjzBBpi12nVniYD6");
pub const DAMM_EVENT_AUTHORITY: Pubkey = pubkey!("3rmHSu74h1ZcmAisVcWerTCiRDQbUrBKmcwptYGjHfet");
pub const DAMM_POOL_AUTHORITY: Pubkey = pubkey!("HLnpSz9h2S4hiLQ43rnSD9XkcUThA7B8hQMKmDaiTLcC");

const SWAP2: [u8; 8] = [65, 75, 63, 76, 235, 91, 91, 136];

fn writable(key: Pubkey) -> AccountMeta {
    AccountMeta::new(key, false)
}
fn readonly(key: Pubkey) -> AccountMeta {
    AccountMeta::new_readonly(key, false)
}
fn optional(key: Option<Pubkey>, program: Pubkey) -> AccountMeta {
    key.map(writable).unwrap_or_else(|| readonly(program))
}

pub struct DlmmSwapAccounts {
    pub lb_pair: Pubkey,
    pub bin_array_bitmap_extension: Option<Pubkey>,
    pub reserve_x: Pubkey,
    pub reserve_y: Pubkey,
    pub user_token_in: Pubkey,
    pub user_token_out: Pubkey,
    pub token_x_mint: Pubkey,
    pub token_y_mint: Pubkey,
    pub oracle: Pubkey,
    pub host_fee_in: Option<Pubkey>,
    pub user: Pubkey,
    pub token_x_program: Pubkey,
    pub token_y_program: Pubkey,
}

impl DlmmSwapAccounts {
    /// The bin arrays follow the fixed accounts in traversal order.
    pub fn swap2(
        &self,
        amount_in: u64,
        min_amount_out: u64,
        bin_arrays: impl IntoIterator<Item = Pubkey>,
    ) -> Instruction {
        let mut accounts = vec![
            writable(self.lb_pair),
            optional(self.bin_array_bitmap_extension, DLMM_ID),
            writable(self.reserve_x),
            writable(self.reserve_y),
            writable(self.user_token_in),
            writable(self.user_token_out),
            readonly(self.token_x_mint),
            readonly(self.token_y_mint),
            writable(self.oracle),
            optional(self.host_fee_in, DLMM_ID),
            AccountMeta::new_readonly(self.user, true),
            readonly(self.token_x_program),
            readonly(self.token_y_program),
            readonly(anchor_spl::memo::ID),
            readonly(DLMM_EVENT_AUTHORITY),
            readonly(DLMM_ID),
        ];
        accounts.extend(bin_arrays.into_iter().map(writable));
        // Empty Borsh vector in RemainingAccountsInfo. The tail contains only bin arrays.
        let data = [
            SWAP2.as_slice(),
            &amount_in.to_le_bytes(),
            &min_amount_out.to_le_bytes(),
            &[0; 4],
        ]
        .concat();
        Instruction {
            program_id: DLMM_ID,
            accounts,
            data,
        }
    }
}

pub struct DammSwapAccounts {
    pub pool: Pubkey,
    pub input_token_account: Pubkey,
    pub output_token_account: Pubkey,
    pub token_a_vault: Pubkey,
    pub token_b_vault: Pubkey,
    pub token_a_mint: Pubkey,
    pub token_b_mint: Pubkey,
    pub payer: Pubkey,
    pub token_a_program: Pubkey,
    pub token_b_program: Pubkey,
    pub referral_token_account: Option<Pubkey>,
}

impl DammSwapAccounts {
    pub fn swap2(&self, amount_in: u64, min_amount_out: u64) -> Instruction {
        let accounts = vec![
            readonly(DAMM_POOL_AUTHORITY),
            writable(self.pool),
            writable(self.input_token_account),
            writable(self.output_token_account),
            writable(self.token_a_vault),
            writable(self.token_b_vault),
            readonly(self.token_a_mint),
            readonly(self.token_b_mint),
            AccountMeta::new_readonly(self.payer, true),
            readonly(self.token_a_program),
            readonly(self.token_b_program),
            optional(self.referral_token_account, DAMM_V2_ID),
            readonly(DAMM_EVENT_AUTHORITY),
            readonly(DAMM_V2_ID),
        ];
        let data = [
            SWAP2.as_slice(),
            &amount_in.to_le_bytes(),
            &min_amount_out.to_le_bytes(),
            &[0], // SwapParameters2.swap_mode = ExactIn
        ]
        .concat();
        Instruction {
            program_id: DAMM_V2_ID,
            accounts,
            data,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check_metas(ix: &Instruction, keys: &[Pubkey], writable: &[usize], signer: usize) {
        assert_eq!(ix.accounts.len(), keys.len());
        for (i, (meta, key)) in ix.accounts.iter().zip(keys).enumerate() {
            assert_eq!(meta.pubkey, *key);
            assert_eq!(meta.is_writable, writable.contains(&i));
            assert_eq!(meta.is_signer, i == signer);
        }
    }

    #[test]
    fn dlmm_native_arguments_and_privileges() {
        let [pool, x, y, input, output, mx, my, oracle, user, px, py, ext, host, bin, next_bin] =
            std::array::from_fn(|_| Pubkey::new_unique());
        let mut accounts = DlmmSwapAccounts {
            lb_pair: pool,
            reserve_x: x,
            reserve_y: y,
            user_token_in: input,
            user_token_out: output,
            token_x_mint: mx,
            token_y_mint: my,
            oracle,
            user,
            token_x_program: px,
            token_y_program: py,
            bin_array_bitmap_extension: None,
            host_fee_in: None,
        };
        let buy = accounts.swap2(513, 258, [bin, next_bin]);
        assert_eq!(buy.program_id, DLMM_ID);
        assert_eq!(
            buy.data,
            [
                65, 75, 63, 76, 235, 91, 91, 136, 1, 2, 0, 0, 0, 0, 0, 0, 2, 1, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0
            ]
        );
        check_metas(
            &buy,
            &[
                pool,
                DLMM_ID,
                x,
                y,
                input,
                output,
                mx,
                my,
                oracle,
                DLMM_ID,
                user,
                px,
                py,
                anchor_spl::memo::ID,
                DLMM_EVENT_AUTHORITY,
                DLMM_ID,
                bin,
                next_bin,
            ],
            &[0, 2, 3, 4, 5, 8, 16, 17],
            10,
        );
        accounts.bin_array_bitmap_extension = Some(ext);
        accounts.host_fee_in = Some(host);
        std::mem::swap(&mut accounts.user_token_in, &mut accounts.user_token_out);
        let sell = accounts.swap2(513, 258, [bin]);
        assert_eq!(sell.accounts[4], AccountMeta::new(output, false));
        assert_eq!(sell.accounts[5], AccountMeta::new(input, false));
        assert_eq!(sell.accounts[1], AccountMeta::new(ext, false));
        assert_eq!(sell.accounts[9], AccountMeta::new(host, false));
        assert_eq!(sell.data, buy.data);
    }

    #[test]
    fn damm_native_arguments_and_privileges() {
        let [pool, input, output, x, y, mx, my, user, px, py, referral] =
            std::array::from_fn(|_| Pubkey::new_unique());
        let mut accounts = DammSwapAccounts {
            pool,
            input_token_account: input,
            output_token_account: output,
            token_a_vault: x,
            token_b_vault: y,
            token_a_mint: mx,
            token_b_mint: my,
            payer: user,
            token_a_program: px,
            token_b_program: py,
            referral_token_account: None,
        };
        let bytes = [
            65, 75, 63, 76, 235, 91, 91, 136, 1, 2, 0, 0, 0, 0, 0, 0, 2, 1, 0, 0, 0, 0, 0, 0, 0,
        ];
        let swap = accounts.swap2(513, 258);
        assert_eq!(swap.program_id, DAMM_V2_ID);
        assert_eq!(swap.data, bytes);
        check_metas(
            &swap,
            &[
                DAMM_POOL_AUTHORITY,
                pool,
                input,
                output,
                x,
                y,
                mx,
                my,
                user,
                px,
                py,
                DAMM_V2_ID,
                DAMM_EVENT_AUTHORITY,
                DAMM_V2_ID,
            ],
            &[1, 2, 3, 4, 5],
            8,
        );
        accounts.referral_token_account = Some(referral);
        std::mem::swap(
            &mut accounts.input_token_account,
            &mut accounts.output_token_account,
        );
        let swap = accounts.swap2(513, 258);
        assert_eq!(swap.accounts[2], AccountMeta::new(output, false));
        assert_eq!(swap.accounts[3], AccountMeta::new(input, false));
        assert_eq!(swap.data, bytes);
        assert_eq!(swap.accounts[11], AccountMeta::new(referral, false));
    }
}
