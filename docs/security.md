# Security model

## Trust boundaries

| Actor | Trusted for | Not trusted for |
|---|---|---|
| Payer | Authorizing their own spend | Choosing merchant status or fee rates |
| Merchant | Their settlement account and accepted assets | Approving their own registry status |
| Registry admin | Approving/suspending merchants | Moving user funds |
| Payment processor | Atomic settlement math | Custody (it never holds payer funds) |
| Treasury signers | Multisig withdrawals and key rotation | Unilateral fund movement below threshold |
| Token contracts | Soroban token interface correctness | — (transfers are balance-checked) |
| Loyalty / escrow / stream admins | Pause and config | Arbitrary balance writes |

Funds move payer → settlement/treasury inside a single processor invocation.
The processor never custody-holds balances.

## Admin key custody

- Production `admin` of `payment-processor`, `merchant-registry`,
  `loyalty-program`, `escrow-service`, and `payment-stream` must be a multisig
  or governance contract, never a single hot key.
- Treasury itself is M-of-N (`threshold` of `MAX_SIGNERS`). Any one signer can
  `freeze`; thawing and withdrawals need the full threshold.
- Rotate keys via `AddSigner` / `RemoveSigner` / `SetThreshold` proposals.
  Removing a signer cancels their open proposals.
- Keep admin, treasury signers, and deployed WASM hashes in the deployment
  record (`docs/deployment.md`, `deployments/<network>.json`).

## Upgrade and migration

- Rebuild and verify on-chain WASM with `make verify NETWORK=...` before
  trusting a deployment (SHA-256 compare against this checkout).
- Storage schema is documented per contract in a `StorageSchema` block at the
  top of each `lib.rs`. Changing keys or types requires a coordinated upgrade;
  never reuse a `DataKey` variant for a different type.
- Escrow carries `CURRENT_SCHEMA_VERSION` and a `migrate` path; bump that
  constant and emit `StorageMigrated` when persistent layouts change.
- Prefer pause-and-migrate over silent rewrites. Emergency: `freeze` treasury,
  `pause` processor/escrow/stream, then rotate keys.

See also `SECURITY.md` (root) for operational assumptions.
