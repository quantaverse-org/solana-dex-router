// Cross-program integration against the real Raydium AMM and DLMM executables.
use anchor_lang::{
    prelude::{pubkey, Pubkey},
    solana_program::instruction::{AccountMeta, Instruction},
};
use litesvm::LiteSVM;
use solana_account::Account;
use solana_dex_router::native::{
    meteora::DlmmSwapAccounts,
    raydium::{swap_base_in_v2, AmmSwapAccounts},
};
use solana_dex_router::{client, Dex, ID};
use solana_keypair::Keypair;
use solana_signer::Signer;
use solana_transaction::Transaction;
use std::path::Path;

const DLMM: Pubkey = pubkey!("LBUZKhRxPF3XUpBCjp4YzTKgLccjZhTSDM9YuVaPwxo");
const AMM: Pubkey = pubkey!("675kPX9MHTjS2zt1qfr1NYHuzeLXfQM9H24wFSUt1Mp8");
const TOKEN: Pubkey = anchor_spl::token::ID;
const USDC: Pubkey = pubkey!("EPjFWdd5AufqSSqeM2qN1xzybapC8G4wEGGkZwyTDt1v");
const WSOL: Pubkey = pubkey!("So11111111111111111111111111111111111111112");
const PAIR: Pubkey = pubkey!("EtAdVRLFH22rjWh3mcUasKFF27WtHhsaCvK27tPFFWig");
const EXPIRED_SLOT: u64 = 100;

fn ro(key: Pubkey) -> AccountMeta {
    AccountMeta::new_readonly(key, false)
}
fn rw(key: Pubkey) -> AccountMeta {
    AccountMeta::new(key, false)
}

fn install(vm: &mut LiteSVM, key: Pubkey, owner: Pubkey, data: Vec<u8>) {
    vm.set_account(
        key,
        Account {
            lamports: 10_000_000_000,
            owner,
            data,
            ..Default::default()
        },
    )
    .unwrap();
}

fn token_account(vm: &mut LiteSVM, owner: Pubkey, mint: Pubkey, amount: u64) -> Pubkey {
    let key = Pubkey::new_unique();
    let mut data = vec![0; 165];
    data[..32].copy_from_slice(mint.as_ref());
    data[32..64].copy_from_slice(owner.as_ref());
    data[64..72].copy_from_slice(&amount.to_le_bytes());
    data[108] = 1; // Initialized
    if mint == WSOL {
        data[109] = 1; // COption::Some(rent reserve)
        data[113..121].copy_from_slice(&2_039_280u64.to_le_bytes());
    }
    let rent = 2_039_280;
    let lamports = if mint == WSOL { rent + amount } else { rent };
    vm.set_account(
        key,
        Account {
            owner: TOKEN,
            data,
            lamports,
            ..Default::default()
        },
    )
    .unwrap();
    key
}

struct Market {
    vm: LiteSVM,
    payer: Keypair,
    users: [Pubkey; 3],
    amm: [Pubkey; 4],
    dlmm: [Pubkey; 6], // mint X, reserves X/Y, oracle, bin arrays
}

impl Market {
    fn new() -> Self {
        let mut vm = LiteSVM::new();
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        vm.add_program_from_file(ID, root.join("../../target/deploy/solana_dex_router.so"))
            .expect("build the router SBF program before cargo test");
        vm.add_program_from_file(AMM, root.join("tests/fixtures/raydium_amm.so"))
            .unwrap();
        vm.add_program_from_file(DLMM, root.join("tests/fixtures/dlmm.so"))
            .unwrap();
        let payer = Keypair::new();
        vm.airdrop(&payer.pubkey(), 1_000_000_000).unwrap();

        // Synthetic USDC/WSOL reserves with the V4 AmmInfo layout.
        let pool = Pubkey::new_unique();
        let (authority, bump) = Pubkey::find_program_address(&[b"amm authority"], &AMM);
        let vault_usdc = token_account(&mut vm, authority, USDC, 1_000_000_000);
        let vault_wsol = token_account(&mut vm, authority, WSOL, 1_000_000_000);
        let mut data = vec![0; 752];
        for (at, val) in [(0, 6u64), (8, u64::from(bump)), (176, 25), (184, 10_000)] {
            data[at..at + 8].copy_from_slice(&val.to_le_bytes());
        }
        for (at, key) in [
            (336, vault_usdc),
            (368, vault_wsol),
            (400, USDC),
            (432, WSOL),
        ] {
            data[at..at + 32].copy_from_slice(key.as_ref());
        }
        install(&mut vm, pool, AMM, data);

        // Official DLMM SDK snapshot. Both directions use the same active bin.
        let fixture =
            |name: &str| std::fs::read(root.join("tests/fixtures/dlmm").join(name)).unwrap();
        let pair = fixture("lb_pair.bin");
        let key_at = |at: usize| Pubkey::new_from_array(pair[at..at + 32].try_into().unwrap());
        let (mint, reserve_x, reserve_y, oracle) =
            (key_at(88), key_at(152), key_at(184), key_at(552));
        let bins = [0i64, -1].map(|index| {
            Pubkey::find_program_address(
                &[b"bin_array", PAIR.as_ref(), &index.to_le_bytes()],
                &DLMM,
            )
            .0
        });
        install(&mut vm, PAIR, DLMM, pair);
        for (key, owner, name) in [
            (mint, TOKEN, "token_x_mint.bin"),
            (reserve_x, TOKEN, "reserve_x.bin"),
            (reserve_y, TOKEN, "reserve_y.bin"),
            (oracle, DLMM, "oracle.bin"),
            (bins[0], DLMM, "bin_array_1.bin"),
            (bins[1], DLMM, "bin_array_2.bin"),
        ] {
            install(&mut vm, key, owner, fixture(name));
        }
        let mut wrapped_sol_mint = vec![0; 82];
        wrapped_sol_mint[44] = 9;
        wrapped_sol_mint[45] = 1;
        install(&mut vm, WSOL, TOKEN, wrapped_sol_mint);
        let users = [
            token_account(&mut vm, payer.pubkey(), USDC, 1_000_000),
            token_account(&mut vm, payer.pubkey(), WSOL, 5_000_000),
            token_account(&mut vm, payer.pubkey(), mint, 1_000_000_000),
        ];
        vm.warp_to_slot(EXPIRED_SLOT - 1);
        Self {
            vm,
            payer,
            users,
            amm: [pool, authority, vault_usdc, vault_wsol],
            dlmm: [mint, reserve_x, reserve_y, oracle, bins[0], bins[1]],
        }
    }

    fn balances(&self) -> [u64; 3] {
        self.users.map(|key| {
            u64::from_le_bytes(
                self.vm.get_account(&key).unwrap().data[64..72]
                    .try_into()
                    .unwrap(),
            )
        })
    }

    fn route(&self, buy: bool, amount_in: u64, min_out: u64) -> Instruction {
        let wallet = self.payer.pubkey();
        let [usdc, wsol, token] = self.users;
        let [pool, authority, vault_usdc, vault_wsol] = self.amm;
        let [mint, reserve_x, reserve_y, oracle, bin0, bin1] = self.dlmm;
        let (path, ray_io, dlmm_io) = if buy {
            ([usdc, wsol, token], [usdc, wsol], [wsol, token])
        } else {
            ([token, wsol, usdc], [wsol, usdc], [token, wsol])
        };
        let ray = AmmSwapAccounts {
            pool,
            authority,
            coin_vault: vault_usdc,
            pc_vault: vault_wsol,
            user_source: ray_io[0],
            user_destination: ray_io[1],
            user_owner: wallet,
        };
        let dlmm = DlmmSwapAccounts {
            lb_pair: PAIR,
            bin_array_bitmap_extension: None,
            reserve_x,
            reserve_y,
            user_token_in: dlmm_io[0],
            user_token_out: dlmm_io[1],
            token_x_mint: mint,
            token_y_mint: WSOL,
            oracle,
            host_fee_in: None,
            user: wallet,
            token_x_program: TOKEN,
            token_y_program: TOKEN,
        };
        // The router replaces each native amount with this hop's actual input.
        let ray = (Dex::RaydiumAmm, swap_base_in_v2(ray, amount_in, min_out));
        let dlmm = (
            Dex::MeteoraDlmm,
            dlmm.swap2(amount_in, min_out, [bin0, bin1]),
        );
        let hops = if buy { [ray, dlmm] } else { [dlmm, ray] };
        client::exact_in(wallet, &path, &hops, amount_in, min_out, EXPIRED_SLOT).unwrap()
    }

    fn submit(&mut self, ix: Instruction) -> Result<(), Vec<String>> {
        let tx = Transaction::new_signed_with_payer(
            &[ix],
            Some(&self.payer.pubkey()),
            &[&self.payer],
            self.vm.latest_blockhash(),
        );
        self.vm
            .send_transaction(tx)
            .map(|_| ())
            .map_err(|err| err.meta.logs)
    }

    fn assert_rollback(&mut self, ix: Instruction, failed_program: Pubkey) {
        let keys: Vec<_> = ix
            .accounts
            .iter()
            .filter(|a| a.is_writable)
            .map(|a| a.pubkey)
            .collect();
        let snapshot = |vm: &LiteSVM| keys.iter().map(|k| vm.get_account(k)).collect::<Vec<_>>();
        let before = snapshot(&self.vm);
        let logs = self.submit(ix).unwrap_err();
        // The runtime also logs the propagated failure for the calling router.
        let first_failure = logs
            .iter()
            .find(|line| line.starts_with("Program ") && line.contains(" failed:"));
        assert!(
            first_failure
                .is_some_and(|line| line.starts_with(&format!("Program {failed_program} failed:"))),
            "{logs:?}"
        );
        assert_eq!(snapshot(&self.vm), before);
    }
}

#[test]
fn buy_and_sell_spend_exact_input_and_preserve_existing_wsol() {
    for (buy, source, destination, amount_in) in [(true, 0, 2, 100_000), (false, 2, 0, 5_000_000)] {
        let mut m = Market::new();
        m.vm.warp_to_slot(EXPIRED_SLOT);
        let before = m.balances();
        assert_eq!(before[1], 5_000_000);
        let ix = m.route(buy, amount_in, 1);
        m.submit(ix).unwrap();
        let after = m.balances();
        assert_eq!(before[source] - after[source], amount_in);
        assert_eq!(before[1], after[1]);
        assert!(after[destination] > before[destination]);
    }
}

#[test]
fn route_expires_one_slot_after_deadline_before_invoking_either_dex() {
    let mut m = Market::new();
    m.vm.warp_to_slot(EXPIRED_SLOT + 1);
    let logs = m.submit(m.route(true, 100_000, 1)).unwrap_err();
    assert!(
        logs.iter()
            .any(|line| line.contains("Error Code: RouteExpired.")),
        "{logs:?}"
    );
    for dex in [AMM, DLMM] {
        let invoke = format!("Program {dex} invoke [");
        assert!(
            !logs.iter().any(|line| line.starts_with(&invoke)),
            "{logs:?}"
        );
    }
}

#[test]
fn insufficient_final_output_rolls_back_both_pools_in_either_direction() {
    for (buy, amount_in, second_dex) in [(true, 100_000, DLMM), (false, 5_000_000, AMM)] {
        let mut m = Market::new();
        m.assert_rollback(m.route(buy, amount_in, u64::MAX), second_dex);
    }
}

#[test]
fn insufficient_input_balance_rolls_back() {
    let mut m = Market::new();
    let amount_in = m.balances()[0] + 1;
    m.assert_rollback(m.route(true, amount_in, 1), AMM);
}

#[test]
fn native_dex_rejects_vault_from_outside_the_pool() {
    let mut m = Market::new();
    for (dex, vault, authority, mint) in [
        (AMM, m.amm[2], m.amm[1], USDC),
        (DLMM, m.dlmm[1], PAIR, m.dlmm[0]),
    ] {
        let mut ix = m.route(true, 100_000, 1);
        let meta = ix.accounts.iter_mut().find(|a| a.pubkey == vault).unwrap();
        // A valid token account with the same authority and mint, outside this pool.
        meta.pubkey = token_account(&mut m.vm, authority, mint, 1_000_000_000);
        m.assert_rollback(ix, dex);
    }
}

#[test]
fn rejects_program_substitution_and_broken_account_chain() {
    let mut m = Market::new();
    let mut ix = m.route(true, 100_000, 1);
    ix.accounts[4] = ro(DLMM);
    m.assert_rollback(ix, ID);
    let mut ix = m.route(true, 100_000, 1);
    ix.accounts[13 + 1 + 4] = rw(m.users[0]); // substitute DLMM user_token_in
    m.assert_rollback(ix, ID);
}

#[test]
fn rejects_foreign_token_authority_and_mismatched_mint() {
    let mut m = Market::new();
    let mut account = m.vm.get_account(&m.users[2]).unwrap();
    let original = account.clone();
    account.data[32..64].copy_from_slice(Pubkey::new_unique().as_ref());
    m.vm.set_account(m.users[2], account).unwrap();
    m.assert_rollback(m.route(true, 100_000, 1), ID);

    // The wallet still owns the destination. DLMM checks its mint against the pool.
    let mut account = original;
    account.data[..32].copy_from_slice(USDC.as_ref());
    m.vm.set_account(m.users[2], account).unwrap();
    m.vm.expire_blockhash();
    m.assert_rollback(m.route(true, 100_000, 1), DLMM);
}
