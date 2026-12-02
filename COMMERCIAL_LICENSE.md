# Licensing & Commercial Use Notice

Required Notice: Copyright (c) 2026 Newsatoshi Contributors (https://newsatoshi.org)

This repository uses a clean **split license** so any commercial or noncommercial developer can immediately adopt the client SDKs, HTTP 402 PayWords reverse proxy, examples, wire protocol, and deployed immutable smart contracts without friction, while keeping the core hosted gateway infrastructure source-available.

---

## 1. Permissive MIT License — Free for Commercial & Noncommercial Use

The following components are licensed under the **MIT License** (see [`sdk/LICENSE-MIT`](sdk/LICENSE-MIT)) and may be freely used, modified, embedded, redistributed, and deployed in **commercial** and noncommercial products, APIs, and agents with zero royalties and zero protocol fees:

- **JavaScript / TypeScript SDK & CLIs (`sdk/js/**`):** `newsatoshi-402.mjs`, `newsatoshi-402.d.ts`, `bin/newsatoshi-paywall.mjs` (the 10-second HTTP 402 PayWords reverse proxy), `bin/newsatoshi-mcp.mjs` (the stdio MCP bridge), `Dockerfile.paywall`, and tests.
- **Python SDK (`sdk/python/**`):** `newsatoshi_402.py`, `pyproject.toml`, and tests.
- **Starter Templates & Benchmarks (`examples/**`):** Cloudflare Worker PayWords proxy, Next.js Vercel AI agent, FastAPI LangChain agent, Paid AI Seller, Universal Interop quickstart, and Rust/JS PayWords benchmarks.
- **AI Agent Skills (`skills/**`):** Claude Code, Cursor, Codex, and Antigravity skill definitions.
- **Wire Protocol (`docs/X402-BATCH-SETTLEMENT-PAYWORDS-SPEC.md`):** Implementing the `x402#4494` `batch-settlement` PayWords HTTP header protocol in any commercial client, proxy, or server is permanently permitted under MIT terms.
- **Commercial On-Chain Contract Interaction Grant:** Any commercial or noncommercial developer, startup, or enterprise is permanently and royalty-free permitted under MIT terms to call, integrate with, route USDC/ETH payments through, and build commercial services atop the immutable deployed contracts (`NewsatoshiPayWordChannel`, `NewsatoshiHtlc`, `NewsatoshiErc7683Settler`, `NewsatoshiAgentClearinghouse`, `NewsatoshiBackingVault`, `NewsatoshiBaseMirror`). *(The `.sol` source files in `bridges/evm/` retain their exact deployed SPDX headers solely so Sourcify bytecode/source verification stays byte-identical.)*

---

## 2. Core Hosted Infrastructure (`PolyForm-Noncommercial-1.0.0`)

Original Newsatoshi Commons hosted Rust gateway code, `RFC-0028` `nsUSD` stablecoin engine, Layer-2 rollup & perfection modules, zkTLS prover, zkVM kernel, and Lean 4 formal kernels (`src/**`, `zkvm/**`, `zktls-prover/**`, `formal/**`) remain licensed under the **PolyForm Noncommercial License 1.0.0** (see [`LICENSE`](LICENSE) and https://polyformproject.org/licenses/noncommercial/1.0.0).

### Permitted Without a Commercial License (Core Infrastructure)
- Reading, inspecting, auditing, and independently verifying proofs, APIs, and Lean 4 formal kernels.
- Personal, educational, academic, and security-research use.
- Non-commercial experimentation, local testing, and personal tool integrations.

### Commercial License Required (Core Infrastructure Only)
Operating a commercial hosted Newsatoshi Commons gateway/SaaS, commercial competing stablecoin or L2 rollup derived from `src/**` / `zkvm/**` / `zktls-prover/**`, or commercial enterprise gateway redistribution requires a separate written commercial license from the copyright holders.

- **Commercial Licensing Inquiries:** `contributors@newsatoshi.org`
