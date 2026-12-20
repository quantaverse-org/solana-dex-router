# Solana DEX Router

无状态 Anchor 程序。调用者选定每一跳的池和钱包代币账户，钱包签一次路由交易。全部 swap 在同一条路由指令中按顺序执行。合约不保存报价或托管余额。

## 买入与卖出

买入和卖出都调用 `swap_exact_in(hops, amount_in, min_out, expired_slot)`。所有金额均为对应 mint 的最小单位。客户端在 `path` 中按顺序传入钱包的 token account 地址，为每一跳指定池。

`expired_slot` 是允许执行的最后一个绝对 slot（`u64`）。例如，客户端通过 RPC 的 `getSlot` 读到 100，希望再保留 10 个 slot，就传入 110。链上在 slot 110 仍可执行，从 111 起会在调用首个 DEX 前返回 `RouteExpired`。旧版客户端需要更新指令编码，补上这个必填参数。

| 路径 | 固定支出 `amount_in` | 最低净到账 `min_out` |
| --- | --- | --- |
| 买入 USDC → WSOL → A | USDC | A |
| 卖出 A → WSOL → USDC | A | USDC |

报价时从起点沿路径逐池估算输出，为最终到账设置 `min_out`。执行时每一跳花掉本次路由上一步实际净到账的全部代币。例如钱包原有 5 WSOL，第一跳收到 0.08 WSOL，第二跳就花 0.08 WSOL，成交后中间账户仍有 5 WSOL。若任一跳无法足额扣款，或末跳净到账低于 `min_out`，整笔交易回滚。买卖两种调用示例见 [client.rs](programs/solana-dex-router/src/client.rs)。

## 指令与账户

项目内的 `native` 模块按 `solana-dex-utils` 使用的账户顺序、签名与读写权限、参数编码构造原生 `Instruction`。客户端准备路由和合约执行 CPI 共用以下接口。合约的直接依赖只有 `anchor-lang` 和 `anchor-spl`。

| DEX | 本地构造接口 | 原生指令编码 |
| --- | --- | --- |
| Raydium AMM v4 | `raydium::swap_base_in_v2` | 指令 16 |
| Raydium CLMM | `raydium::swap_v2_instruction` | `is_base_input = true` |
| Orca Whirlpool | `orca::SwapV2::instruction_with_remaining_accounts` | `amount_specified_is_input = true` |
| Meteora DLMM | `meteora::DlmmSwapAccounts::swap2` | `Swap2` |
| Meteora DAMM v2 | `meteora::DammSwapAccounts::swap2` | `Swap2`，模式 0 |

`client::exact_in` 从 `[(Dex, Instruction)]` 提取每跳的程序和账户。钱包签署的路由参数指定首跳输入量和末跳最低到账。链上根据这些参数和实际余额变化构造各跳 CPI 的指令数据。完整组装示例见 [Market::route](programs/solana-dex-router/tests/routes.rs)。

链上账户顺序为钱包 signer、路径上的 N+1 个可写 token account，随后是每跳的 DEX 可执行程序和该 swap 的原生账户列表。`Hop.account_count` 仅计原生账户，保留重复项、可选账户占位符、tick arrays 或 bin arrays。Raydium CLMM 的本地构造器与 `solana-dex-utils` 均传入 Memo v3，路由客户端按原样复制各跳的账户列表。合约默认启用 Anchor 的 `solana-v4` feature。Rust 客户端依赖本 crate 时可加上 `features = ["no-entrypoint"]`。

链上使用本地构造器指定的 DEX 程序、swap 指令和账户权限。路由把本跳的签名者和用户代币账户绑定到钱包及路径，并按 CPI 前后的余额差检查实际扣款和净到账。池与金库、池内 mint、oracle 以及交易用到的 tick 或 bin 是否匹配，由对应的 DEX 在执行 swap 时校验。任一层拒绝交易，之前各跳的状态变更一起回滚。

WSOL 使用预先准备好的 SPL token account。Raydium AMM 使用传统 SPL Token。其余适配器支持原生池允许的 SPL Token 和 Token-2022 组合。本版的账户格式不提供 transfer hook 所需的额外账户，Meteora 的 host fee 与 referral 使用空位。

## 本地编译与测试

本机使用 Rust 1.97.1、Anchor 1.2.2 和 LiteSVM 0.18.2。在项目根目录运行以下命令。测试直接加载 SBF 二进制与本地池快照，无需 RPC 或运行 validator。

```sh
anchor build --ignore-keys
cargo test --workspace --locked
```

本机旧版 Solana CLI 自带的 SBF 编译器链接失效。本次使用项目内缓存的 cargo-build-sbf 4.6.0 和 platform-tools v1.57，可用下列命令重建。

```sh
PATH="$PWD/target/sbf-cli/bin:$PATH" SOLANA_PLATFORM_TOOLS_DIR="$PWD/target/sbf-cache" anchor build --ignore-keys
cargo test --workspace --locked --offline
```

[交易测试](programs/solana-dex-router/tests/routes.rs) 使用真实 Raydium AMM 和 Meteora DLMM 程序、构造的 USDC/WSOL 池及 DLMM 的 WSOL/A 池快照。用例验证两个方向的固定输入成交、原有 WSOL 余额、输出不足回滚后所有可写代币及池账户逐字节恢复，以及程序、账户、权限和 mint 校验。Solana 的交易费由 fee payer 支付。

本次还在 LiteSVM 中分别通过路由执行了 Raydium CLMM、Orca Whirlpool 和 Meteora DAMM v2 的固定输入交易。CLMM 和 DAMM v2 使用只读获取的池快照，Whirlpool 使用构造的池与 tick arrays。常规测试中的五个 DEX 指令编码使用固定 ABI 字节断言。

### 离线测试数据

`tests/fixtures/raydium_amm.so` 来自公开程序 `675kPX9MHTjS2zt1qfr1NYHuzeLXfQM9H24wFSUt1Mp8` 的只读 program dump，SHA256 为 `3bcf0828cf38e5f703adbf31dc1bf81f0a1254dcb176ca950ae52231c20e6d14`。

`tests/fixtures/dlmm.so` 和池账户来自 Meteora DLMM SDK 的测试数据，程序 SHA256 为 `942f609d03440911f15c40e8df1733d808670768fd9042af1de956964fb2f0e6`。[上游快照与程序](https://github.com/MeteoraAg/dlmm-sdk/tree/2f540c2107988e0f97efa5917100bb912c96c17a/commons/tests)
