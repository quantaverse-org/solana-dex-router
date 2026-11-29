//! Whirlpool SwapV2 wire interface, matching orca_whirlpools_client 8.0.0.
use anchor_lang::{
    prelude::*,
    solana_program::instruction::{AccountMeta, Instruction},
};

pub const ID: Pubkey = pubkey!("whirLbMiicVdio4qvUfM5KAg6Ct8VwpYzGff3uctyCc");
pub const SWAP_V2_DISCRIMINATOR: [u8; 8] = [43, 4, 237, 11, 26, 201, 30, 98];

pub struct SwapV2 {
    pub token_program_a: Pubkey,
    pub token_program_b: Pubkey,
    pub memo_program: Pubkey,
    pub token_authority: Pubkey,
    pub whirlpool: Pubkey,
    pub token_mint_a: Pubkey,
    pub token_mint_b: Pubkey,
    pub token_owner_account_a: Pubkey,
    pub token_vault_a: Pubkey,
    pub token_owner_account_b: Pubkey,
    pub token_vault_b: Pubkey,
    pub tick_array0: Pubkey,
    pub tick_array1: Pubkey,
    pub tick_array2: Pubkey,
    pub oracle: Pubkey,
}

pub struct SwapV2InstructionArgs {
    pub amount: u64,
    pub other_amount_threshold: u64,
    pub sqrt_price_limit: u128,
    pub a_to_b: bool,
    pub remaining_accounts_info: Option<RemainingAccountsInfo>,
}

impl AnchorSerialize for SwapV2InstructionArgs {
    fn serialize<W: std::io::Write>(&self, writer: &mut W) -> std::io::Result<()> {
        (
            self.amount,
            self.other_amount_threshold,
            self.sqrt_price_limit,
            true, // amount_specified_is_input
            self.a_to_b,
            &self.remaining_accounts_info,
        )
            .serialize(writer)
    }
}

#[derive(AnchorSerialize)]
pub struct RemainingAccountsInfo {
    pub slices: Vec<RemainingAccountsSlice>,
}

#[derive(AnchorSerialize)]
pub struct RemainingAccountsSlice {
    pub accounts_type: AccountsType,
    pub length: u8,
}

// The native Borsh enum assigns ordinal 6 to SupplementalTickArrays.
#[derive(AnchorSerialize)]
pub enum AccountsType {
    TransferHookA,
    TransferHookB,
    TransferHookReward,
    TransferHookInput,
    TransferHookIntermediate,
    TransferHookOutput,
    SupplementalTickArrays,
}

impl SwapV2 {
    pub fn instruction_with_remaining_accounts(
        &self,
        args: SwapV2InstructionArgs,
        remaining_accounts: &[AccountMeta],
    ) -> Instruction {
        let ro = |key| AccountMeta::new_readonly(key, false);
        let rw = |key| AccountMeta::new(key, false);
        let mut accounts = Vec::with_capacity(15 + remaining_accounts.len());
        accounts.extend([
            ro(self.token_program_a),
            ro(self.token_program_b),
            ro(self.memo_program),
            AccountMeta::new_readonly(self.token_authority, true),
            rw(self.whirlpool),
            ro(self.token_mint_a),
            ro(self.token_mint_b),
            rw(self.token_owner_account_a),
            rw(self.token_vault_a),
            rw(self.token_owner_account_b),
            rw(self.token_vault_b),
            rw(self.tick_array0),
            rw(self.tick_array1),
            rw(self.tick_array2),
            rw(self.oracle),
        ]);
        accounts.extend_from_slice(remaining_accounts);
        let mut data = SWAP_V2_DISCRIMINATOR.to_vec();
        args.serialize(&mut data)
            .expect("serializing swap args into Vec");
        Instruction {
            program_id: ID,
            accounts,
            data,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn swap_v2_matches_native_account_order_privileges_and_data() {
        let keys: [Pubkey; 17] = std::array::from_fn(|_| Pubkey::new_unique());
        let accounts = SwapV2 {
            token_program_a: keys[0],
            token_program_b: keys[1],
            memo_program: keys[2],
            token_authority: keys[3],
            whirlpool: keys[4],
            token_mint_a: keys[5],
            token_mint_b: keys[6],
            token_owner_account_a: keys[7],
            token_vault_a: keys[8],
            token_owner_account_b: keys[9],
            token_vault_b: keys[10],
            tick_array0: keys[11],
            tick_array1: keys[12],
            tick_array2: keys[13],
            oracle: keys[14],
        };
        for (a_to_b, count, suffix) in [
            (false, 0, &[1, 0, 0][..]),
            (true, 2, &[1, 1, 1, 1, 0, 0, 0, 6, 2][..]),
        ] {
            let extra: Vec<_> = keys[15..15 + count]
                .iter()
                .map(|k| AccountMeta::new(*k, false))
                .collect();
            let ix = accounts.instruction_with_remaining_accounts(
                SwapV2InstructionArgs {
                    amount: 7,
                    other_amount_threshold: 11,
                    sqrt_price_limit: 0,
                    a_to_b,
                    remaining_accounts_info: (count > 0).then(|| RemainingAccountsInfo {
                        slices: vec![RemainingAccountsSlice {
                            accounts_type: AccountsType::SupplementalTickArrays,
                            length: count as u8,
                        }],
                    }),
                },
                &extra,
            );
            assert_eq!(ix.program_id, ID);
            assert_eq!(ix.accounts.len(), 15 + count);
            for (i, meta) in ix.accounts.iter().enumerate() {
                assert_eq!(meta.pubkey, keys[i]);
                assert_eq!(meta.is_signer, i == 3);
                assert_eq!(meta.is_writable, i == 4 || i >= 7);
            }
            assert_eq!(&ix.data[..8], &[43, 4, 237, 11, 26, 201, 30, 98]);
            assert_eq!(&ix.data[8..16], &7u64.to_le_bytes());
            assert_eq!(&ix.data[16..24], &11u64.to_le_bytes());
            assert_eq!(&ix.data[24..40], &[0; 16]);
            assert_eq!(&ix.data[40..], suffix);
        }
    }
}
