//! Supply swap instructions built with [`crate::native`] in execution order.
//! The client uses their account lists. The router constructs each CPI's data
//! from the route limits and the preceding balance changes.
//! The path contains wallet-owned token account addresses. All amounts are base units.
//!
//! ```
//! # use anchor_lang::prelude::*;
//! # use anchor_lang::solana_program::instruction::Instruction;
//! # use solana_dex_router::{client::*, Dex};
//! # fn routes(wallet: Pubkey, usdc: Pubkey, wsol: Pubkey, token_a: Pubkey,
//! #   buy: &[(Dex, Instruction)], sell: &[(Dex, Instruction)]) -> Result<()> {
//! let buy_ix = exact_in(wallet, &[usdc, wsol, token_a], buy, 10_000_000, 900)?;
//! let sell_ix = exact_in(wallet, &[token_a, wsol, usdc], sell, 1_100, 10_000_000)?;
//! # Ok(()) }
//! ```
use crate::{instruction, Dex, Hop, RouterError};
use anchor_lang::{
    prelude::*,
    solana_program::instruction::{AccountMeta, Instruction},
    InstructionData,
};

pub fn exact_in(
    wallet: Pubkey,
    path: &[Pubkey],
    native: &[(Dex, Instruction)],
    amount_in: u64,
    min_out: u64,
) -> Result<Instruction> {
    require!(
        amount_in > 0 && !native.is_empty() && path.len() == native.len() + 1,
        RouterError::InvalidRoute
    );
    let mut accounts = vec![AccountMeta::new_readonly(wallet, true)];
    accounts.extend(path.iter().map(|&key| AccountMeta::new(key, false)));
    let mut hops = Vec::with_capacity(native.len());
    for (dex, ix) in native {
        let account_count =
            u8::try_from(ix.accounts.len()).map_err(|_| RouterError::InvalidAccounts)?;
        hops.push(Hop {
            dex: *dex,
            account_count,
        });
        accounts.push(AccountMeta::new_readonly(ix.program_id, false));
        let start = accounts.len();
        accounts.extend_from_slice(&ix.accounts);
        // solana-dex-utils supplies Memo v4. The deployed CLMM SwapSingleV2
        // accepts Memo v3 in this fixed slot.
        if *dex == Dex::RaydiumClmm
            && ix.accounts.get(10).is_some_and(|memo| {
                memo.pubkey == pubkey!("Memo4c2pN8afCj432Lb7RMVKi9PbQnnW7ewFFaV3oAH")
            })
        {
            accounts[start + 10] = AccountMeta::new_readonly(anchor_spl::memo::ID, false);
        }
    }
    Ok(Instruction {
        program_id: crate::ID,
        accounts,
        data: instruction::SwapExactIn {
            hops,
            amount_in,
            min_out,
        }
        .data(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adapts_reference_clmm_memo_account() {
        let mut native = Instruction {
            program_id: pubkey!("CAMMCzo5YL8w4VFF8KVHrK22GGUsp5VTaW7grrKgrWqK"),
            accounts: vec![AccountMeta::new_readonly(Pubkey::new_unique(), false); 14],
            data: vec![],
        };
        native.accounts[10].pubkey = pubkey!("Memo4c2pN8afCj432Lb7RMVKi9PbQnnW7ewFFaV3oAH");
        let path = [Pubkey::new_unique(), Pubkey::new_unique()];
        let ix = exact_in(
            Pubkey::new_unique(),
            &path,
            &[(Dex::RaydiumClmm, native)],
            1,
            1,
        )
        .unwrap();
        assert_eq!(
            ix.accounts[4 + 10],
            AccountMeta::new_readonly(anchor_spl::memo::ID, false)
        );
    }

    #[test]
    fn builds_exact_in_with_native_account_groups() {
        let wallet = Pubkey::new_unique();
        let path = [Pubkey::new_unique(), Pubkey::new_unique()];
        let sample = Instruction {
            program_id: Pubkey::new_unique(),
            accounts: vec![
                AccountMeta::new_readonly(wallet, true),
                AccountMeta::new(path[0], false),
            ],
            data: vec![],
        };
        let native = [(Dex::OrcaWhirlpool, sample.clone())];
        let ix = exact_in(wallet, &path, &native, 5, 6).unwrap();
        assert_eq!(ix.program_id, crate::ID);
        let expected = [
            AccountMeta::new_readonly(wallet, true),
            AccountMeta::new(path[0], false),
            AccountMeta::new(path[1], false),
            AccountMeta::new_readonly(sample.program_id, false),
            sample.accounts[0].clone(),
            sample.accounts[1].clone(),
        ];
        assert_eq!(ix.accounts, expected);
        let hops = vec![Hop {
            dex: Dex::OrcaWhirlpool,
            account_count: 2,
        }];
        assert_eq!(
            ix.data,
            instruction::SwapExactIn {
                hops,
                amount_in: 5,
                min_out: 6
            }
            .data()
        );
        assert!(exact_in(wallet, &path[..1], &native, 5, 0).is_err());
        assert!(exact_in(wallet, &path, &native, 0, 0).is_err());
    }
}
