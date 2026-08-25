# Contract Storage Layout and Data Model

This document is the **primary reference** for every storage key, data type, and persistence
decision in the SoroStream contract. Use it alongside
[`docs/STORAGE.md`](./STORAGE.md) (decision guide) and
[`docs/adr/0003-storage-layout.md`](./adr/0003-storage-layout.md) (design rationale).

Source of truth: `contracts/stream/src/storage.rs` and `contracts/stream/src/types.rs`.

---

## Contents

1. [Overview — Storage Tiers](#1-overview--storage-tiers)
2. [Instance Storage Keys](#2-instance-storage-keys)
3. [Persistent Storage Keys](#3-persistent-storage-keys)
   - [3.1 Stream Records](#31-stream-records)
   - [3.2 Address Indexes](#32-address-indexes)
   - [3.3 Nonce Guards](#33-nonce-guards)
   - [3.4 Global Index](#34-global-index)
   - [3.5 Admin Audit Log](#35-admin-audit-log)
   - [3.6 Access-Control Lists](#36-access-control-lists)
   - [3.7 Delegation and Federation](#37-delegation-and-federation)
   - [3.8 Rate Limiting](#38-rate-limiting)
   - [3.9 Fee Accounting](#39-fee-accounting)
   - [3.10 Migration Guards](#310-migration-guards)
4. [Stream Struct Fields](#4-stream-struct-fields)
5. [Stream ID Derivation](#5-stream-id-derivation)
6. [Storage Size Estimation](#6-storage-size-estimation)
7. [TTL and Rent Mechanics](#7-ttl-and-rent-mechanics)
8. [Cleanup Behaviour](#8-cleanup-behaviour)
9. [Upgrade Safety](#9-upgrade-safety)
10. [Storage Footprint Benchmarks](#10-storage-footprint-benchmarks)

---

## 1. Overview — Storage Tiers

Soroban exposes three storage tiers. SoroStream uses only **instance** and **persistent**;
temporary storage is explicitly prohibited for any data that must survive beyond the creating
transaction.

```
┌──────────────────────────────────────────────────────────────────┐
│                     INSTANCE STORAGE                             │
│  Tied to the contract instance. Preserved across WASM upgrades.  │
│  TTL is automatically bumped on every contract invocation.       │
│                                                                  │
│  Used for: global configuration, protocol parameters, stats.     │
└──────────────────────────────────────────────────────────────────┘

┌──────────────────────────────────────────────────────────────────┐
│                   PERSISTENT STORAGE                             │
│  Independent ledger entries. Each has its own TTL that must      │
│  be extended or the entry can be evicted by the network.         │
│                                                                  │
│  Used for: stream records, address indexes, nonce guards,        │
│  ACLs, delegation, federation, rate-limit state, fee totals.     │
└──────────────────────────────────────────────────────────────────┘

┌──────────────────────────────────────────────────────────────────┐
│                    TEMPORARY STORAGE                             │
│  NOT USED. Entries silently disappear when TTL lapses.           │
│  Do not store any data clients rely on here.                     │
│  See STORAGE.md §"The mistake we are documenting (issue #1)".    │
└──────────────────────────────────────────────────────────────────┘
```

| Tier | SDK accessor | Survives upgrade? | Rent model |
|------|-------------|:-----------------:|-----------|
| Instance | `env.storage().instance()` | Yes | Bumped automatically on invocation |
| Persistent | `env.storage().persistent()` | Yes | Per-entry TTL; must be extended |
| Temporary | `env.storage().temporary()` | No | Fixed TTL; no extension |

---

## 2. Instance Storage Keys

All keys below use `Symbol` literals stored via `env.storage().instance()`. They represent
fixed-cardinality contract-wide configuration. Adding unbounded-cardinality data to instance
storage is forbidden.

| Key literal | Value type | Description |
|-------------|-----------|-------------|
| `Symbol("admin")` | `Address` | Contract administrator — the only address authorised to call privileged management functions. |
| `Symbol("paused")` | `bool` | Emergency pause flag. When `true`, all mutating instructions revert with `ContractPaused`. |
| `Symbol("p_exp")` | `u64` | Auto-unpause expiry timestamp (Unix seconds). The contract automatically clears the pause flag once the ledger time exceeds this value. `0` means no auto-unpause is scheduled. |
| `Symbol("fee_bps")` | `u32` | Protocol fee in basis points (0–10 000). Applied to the deposit at stream creation. |
| `Symbol("treasury")` | `Address` | Address that receives protocol fees. |
| `Symbol("cf_xlm")` | `i128` | Flat XLM creation fee in stroops charged per `create_stream` call, in addition to the basis-point fee. |
| `Symbol("pnd_fee")` | `(u32, u64)` | Pending fee proposal: `(new_bps, unlock_time)`. A time-locked proposal that becomes effective after `unlock_time`. |
| `Symbol("min_dur")` | `u64` | Minimum stream duration in seconds. `create_stream` rejects shorter durations. |
| `Symbol("max_dur")` | `u64` | Maximum stream duration in seconds. `create_stream` rejects longer durations. |
| `Symbol("max_streams")` | `u32` | Global active-stream cap. New streams are rejected once this count is reached. |
| `Symbol("wl_enabled")` | `bool` | Recipient whitelist enabled flag. When `true`, only whitelisted recipient addresses may receive streams. |
| `Symbol("tk_wl_en")` | `bool` | Token whitelist enabled flag. When `true`, only whitelisted token addresses may be used. |
| `Symbol("wd_cool")` | `u64` | Withdrawal cooldown in seconds. A recipient may not call `withdraw` more than once per this interval. |
| `Symbol("guardian")` | `Address` | Guardian address authorised to pause the contract in emergencies without full admin rights. |
| `Symbol("governance")` | `Address` | Governance address for protocol parameter proposals (e.g., fee changes). |
| `Symbol("version")` | `String` | Contract version string (e.g., `"1.3.0"`). Set during deployment and bumped on upgrades. |
| `Symbol("stats")` | `Stats` | Aggregate protocol statistics (total streams created, total volume, etc.). |
| `Symbol("expiry_win")` | `u32` | Expiry warning window in ledgers. An event is emitted when a stream's TTL drops below this threshold. |
| `Symbol("new_s_cap")` | `u32` | New-sender stream cap. Limits how many concurrent streams a first-time sender may create before being promoted. |
| `Symbol("promo_thr")` | `u32` | Sender promotion threshold (lifetime stream count). Once a sender reaches this count they are no longer subject to `new_s_cap`. |
| `Symbol("max_fut_st")` | `u64` | Maximum future start-time offset in seconds. `create_stream` rejects `start_time > now + max_fut_st`. |
| `Symbol("grace_per")` | `u32` | Grace period in ledgers after a stream's `end_time` before the entry is eligible for cleanup. |
| `Symbol("rl_window")` | `u64` | Rate limit window in seconds. Used to bucket per-sender creation counts. |
| `Symbol("rl_max")` | `u32` | Rate limit max creations per `rl_window` per sender (unless exempt). |
| `Symbol("max_s_ptk")` | `u32` | Maximum concurrent streams per token address, globally. |

---

## 3. Persistent Storage Keys

Persistent keys are stored via `env.storage().persistent()`. Each entry has its own TTL and is
independently evictable. The contract reads/writes the minimum number of entries per call to
stay within Soroban per-transaction resource limits.

### 3.1 Stream Records

| Key type | Key value | Value type | Description |
|----------|----------|-----------|-------------|
| `u64` | `stream_id` | `Stream` | The full stream struct for the stream with this ID. Bare `u64` keys are reserved exclusively for `Stream` records — no other feature may use a bare integer key. |

### 3.2 Address Indexes

The counter+slot pattern keeps index appends at O(1) and avoids re-serialising growing `Vec`s.
See [ADR-0003](./adr/0003-storage-layout.md) for the design rationale.

| Key type | Key value | Value type | Description |
|----------|----------|-----------|-------------|
| `(Symbol, Address)` | `("sc", sender)` | `u32` | Number of streams created by `sender` (sender stream count). |
| `(Symbol, Address, u32)` | `("s", sender, idx)` | `u64` | Stream ID at index slot `idx` for `sender`. Slots are never deleted; stale slots (pointing to removed streams) are filtered at query time. |
| `(Symbol, Address)` | `("rc", recipient)` | `u32` | Number of streams targeting `recipient` (recipient stream count). |
| `(Symbol, Address, u32)` | `("r", recipient, idx)` | `u64` | Stream ID at index slot `idx` for `recipient`. Same stale-filtering rules as sender slots. |

### 3.3 Nonce Guards

| Key type | Key value | Value type | Description |
|----------|----------|-----------|-------------|
| `(Symbol, Address, u64)` | `("n", sender, nonce)` | `bool` | Idempotency guard. Written `true` at stream creation; never deleted. Prevents replay of the same `(sender, nonce)` pair across ledger boundaries. |

### 3.4 Global Index

| Key type | Key value | Value type | Description |
|----------|----------|-----------|-------------|
| `(Symbol, u64)` | `("gi", idx)` | `u64` | Global stream index slot `idx`. Enables paginated enumeration of all streams ever created via `get_all_stream_ids`. |

### 3.5 Admin Audit Log

| Key type | Key value | Value type | Description |
|----------|----------|-----------|-------------|
| `(Symbol, u32)` | `("admin_log", idx)` | `AuditEntry` | Circular admin audit log entry at slot `idx`. Overwrites the oldest entry once the log is full. |

### 3.6 Access-Control Lists

| Key type | Key value | Value type | Description |
|----------|----------|-----------|-------------|
| `(Symbol, Address)` | `("wl", address)` | `bool` | Recipient whitelist entry. Present and `true` when `address` is an approved recipient (only checked when `wl_enabled` is `true`). |
| `(Symbol, Address)` | `("tk_wl", token)` | `bool` | Token whitelist entry. Present and `true` when `token` is an approved stream token (only checked when `tk_wl_en` is `true`). |
| `(Symbol, Address)` | `("fee_ex", address)` | `bool` | Fee-exempt flag. When present and `true`, no protocol fee is charged for streams created by or targeting `address`. |
| `(Symbol, Address)` | `("blocked", address)` | `bool` | Blocklist entry. When `true`, the address may not interact with the contract. |

### 3.7 Delegation and Federation

| Key type | Key value | Value type | Description |
|----------|----------|-----------|-------------|
| `(Symbol, u64)` | `("del", stream_id)` | `Address` | Delegate address for `stream_id`. A delegate may call `withdraw` on behalf of the recipient. Not set if no delegation is active. |
| `(Symbol, String)` | `("fed", name)` | `Address` | Federation name-to-address mapping. Resolves human-readable handles to contract addresses. |

### 3.8 Rate Limiting

| Key type | Key value | Value type | Description |
|----------|----------|-----------|-------------|
| `(Symbol, Address)` | `("s_lc", sender)` | `u32` | Sender lifetime stream count. Used for promotion threshold checks. Monotonically increasing; never decremented. |
| `(Symbol, Address)` | `("s_rl", sender)` | `(u32, u64)` | Sender rate-limit state: `(count, window_start)`. `count` is the number of streams created in the current window. Resets when `now > window_start + rl_window`. |
| `(Symbol, Address)` | `("rl_ex", address)` | `bool` | Rate-limit exempt flag. When `true`, the address bypasses per-sender creation rate limits. |
| `(Symbol, Address)` | `("tk_ct", token)` | `u32` | Per-token global active stream count. Checked against `max_s_ptk` at creation. |
| `(Symbol, Address)` | `("tk_s_lim", sender)` | `u32` | Per-sender stream limit override set by an admin for a specific sender. Overrides the global `max_streams` cap for that address. |

### 3.9 Fee Accounting

| Key type | Key value | Value type | Description |
|----------|----------|-----------|-------------|
| `(Symbol, Address)` | `("fee_col", token)` | `i128` | Accumulated protocol fees collected for `token` (in the token's native unit). Updated on every `create_stream` that charges a fee. |
| `(Symbol, Address)` | `("tier", token)` | `u32` | Per-token fee tier override in basis points. When present, overrides the global `fee_bps` for streams using `token`. |

### 3.10 Migration Guards

| Key type | Key value | Value type | Description |
|----------|----------|-----------|-------------|
| `(Symbol, String)` | `("mig", name)` | `bool` | Applied migration guard. Written `true` by one-time data-migration scripts so they cannot run twice. Never deleted after writing. |

---

## 4. Stream Struct Fields

The `Stream` struct is defined in `contracts/stream/src/types.rs` and stored as the value for
bare `u64` persistent keys. All monetary amounts use `i128` (see
[ADR-0001](./adr/0001-amount-type-i128.md)).

| Field | Type | Description |
|-------|------|-------------|
| `id` | `u64` | Unique stream identifier (derived via SHA-256 — see §5). |
| `sender` | `Address` | Address that funded the stream. |
| `recipient` | `Address` | Address entitled to withdraw streamed tokens. |
| `token` | `Address` | SAC or custom token contract address. |
| `deposit` | `i128` | Total token amount deposited at creation (gross, before fee deduction). |
| `flow_rate` | `i128` | Tokens released per second (`deposit_after_fee / duration_seconds`). |
| `start_time` | `u64` | Unix timestamp (seconds) when streaming begins. May be in the future. |
| `cliff_time` | `u64` | Unix timestamp before which `withdraw` pays out nothing. `0` means no cliff. |
| `lock_until` | `u64` | Unix timestamp before which the sender cannot cancel the stream. `0` means no lock. |
| `end_time` | `u64` | Unix timestamp when the stream is fully vested. `end_time = start_time + duration`. |
| `last_withdraw_time` | `u64` | Unix timestamp of the most recent successful withdrawal. Starts at `start_time`. |
| `status` | `StreamStatus` | Enum: `Active`, `Paused`, `Cancelled`, `Completed`. |
| `auto_renew` | `bool` | If `true`, the stream resets to `start_time = old end_time` upon completion instead of expiring. |
| `allow_recipient_termination` | `bool` | If `true`, the recipient may call `cancel_stream` to end the stream early. |
| `last_pause_time` | `u64` | Unix timestamp of the last time the stream was paused. Used to compute earned amount during pauses. |
| `total_withdrawn` | `i128` | Cumulative amount already withdrawn by the recipient. |
| `metadata` | `String` | Arbitrary UTF-8 metadata string set at creation (e.g., payroll reference, grant ID). |
| `metadata_uri` | `String` | Optional URI pointing to off-chain metadata (IPFS CID, HTTPS URL). |
| `milestones` | `Vec<Milestone>` | Ordered list of milestone structs. Withdrawals may be gated on milestone completion. Empty if not used. |
| `locked` | `bool` | Admin-level emergency lock flag. Prevents all withdrawals when `true`. |
| `holdback_amount` | `i128` | Amount withheld from automatic streaming and released only when the sender explicitly unlocks it. |
| `holdback_claimed` | `bool` | Whether `holdback_amount` has been released to the recipient. |
| `is_step_vesting` | `bool` | If `true`, tokens are released in discrete tranches rather than continuously. |
| `tranches_claimed` | `u32` | Number of step-vesting tranches the recipient has already claimed. |
| `oracle` | `Option<Address>` | Optional price-oracle contract address for exchange-rate-gated withdrawals. |
| `max_price_deviation_bps` | `u32` | Maximum tolerated oracle price deviation in basis points before withdrawals are halted. |
| `creation_price` | `i128` | Oracle price at stream creation, used as the baseline for `max_price_deviation_bps`. |
| `curve` | `CurveType` | Vesting curve shape: `Linear`, `Exponential`, `Logarithmic`, `Custom`. |
| `withdrawal_steps` | `Vec<WithdrawalStep>` | Custom withdrawal schedule — list of `(timestamp, amount)` pairs. Used when `curve == Custom`. |
| `current_step` | `u32` | Index into `withdrawal_steps` of the next unclaimed step. |
| `min_withdrawal_amount` | `i128` | Minimum amount that must be claimable for `withdraw` to succeed. Prevents dust withdrawals. |
| `non_transferable` | `bool` | If `true`, the stream's recipient cannot be changed via delegation or transfer. |
| `requires_recipient_approval` | `bool` | If `true`, the recipient must approve the stream before tokens start flowing. |
| `approval_timestamp` | `u64` | Unix timestamp when the recipient approved the stream. `0` if not yet approved. |
| `sender_locked` | `bool` | Whether the sender is prevented from topping up or modifying the stream. |
| `expiry_warning_emitted` | `bool` | Whether the TTL expiry warning event has already been emitted for this stream. |
| `redirect_to_stream_id` | `Option<u64>` | If set, redirects payouts to another stream ID (used by partial-cancel to chain streams). |
| `is_dual_stream` | `bool` | If `true`, this stream is one half of a paired bidirectional stream. |

---

## 5. Stream ID Derivation

Stream IDs are **not** sequential counters. They are derived deterministically from the stream's
creation parameters using SHA-256, making them collision-resistant and independent of global
counter state.

### Algorithm

```
preimage = sender_xdr || recipient_xdr || start_time_be8 || nonce_be8

hash     = SHA-256(preimage)

stream_id = u64::from_be_bytes(hash[0..8])
```

Where:
- `sender_xdr` — XDR-encoded sender `Address` (variable length)
- `recipient_xdr` — XDR-encoded recipient `Address` (variable length)
- `start_time_be8` — `start_time` as 8 big-endian bytes
- `nonce_be8` — per-sender nonce as 8 big-endian bytes (incremented each creation)
- `||` — byte concatenation

### Nonce

The nonce is tracked per sender via the `("n", sender, nonce) → bool` persistent entry (see
§3.3). The current nonce is read, the new nonce guard is written, and the nonce increments. This
means two calls to `create_stream` with the same parameters and the same `start_time` still
produce different IDs because the nonce differs.

### Collision probability

With a 64-bit truncation of SHA-256 the birthday-paradox collision probability for *N* streams
is approximately `N² / 2⁶⁴`. At 10 million streams this is ~0.000003% — negligible for
practical deployments.

### Diagram

```
sender_xdr ──┐
             │
recipient_xdr─┤
             ├──► SHA-256 ──► hash[0..8] ──► u64 stream_id
start_time   │
(8 bytes BE) ─┤
             │
nonce        ─┘
(8 bytes BE)
```

### Source reference

`contracts/stream/src/storage.rs` — function `derive_stream_id`.

---

## 6. Storage Size Estimation

### Per-stream entries at creation

| Persistent entry | Key size (bytes) | Value size (bytes) | Notes |
|-----------------|----------------:|-------------------:|-------|
| Stream record | 8 (bare `u64`) | ~500 | 2× `Address` (64 B each) + `i128` × several + `u64` × several + enums, bools, optional fields; grows with populated `Vec` fields |
| Sender count `("sc", sender)` | ~40 | 4 (`u32`) | Symbol + Address |
| Sender slot `("s", sender, idx)` | ~44 | 8 (`u64`) | Symbol + Address + u32 index |
| Recipient count `("rc", recipient)` | ~40 | 4 (`u32`) | Symbol + Address |
| Recipient slot `("r", recipient, idx)` | ~44 | 8 (`u64`) | Symbol + Address + u32 index |
| Global index slot `("gi", idx)` | ~12 | 8 (`u64`) | Symbol + u64 index |
| Nonce guard `("n", sender, nonce)` | ~48 | 1 (`bool`) | Symbol + Address + u64 nonce |

**Estimated total per stream: ~720 bytes across 7 persistent entries** (using a base `Stream`
with no milestones, no custom curve steps, and no oracle).

Streams with populated `Vec` fields (`milestones`, `withdrawal_steps`) are proportionally
larger. Each `Milestone` adds ~50 bytes; each `WithdrawalStep` adds ~16 bytes.

### Formula

For a deployment with **S** unique senders, **R** unique recipients, and **N** total streams
(assuming each stream has a unique sender and unique recipient — worst case):

```
Instance storage:       ~25 entries, ~500 bytes total (fixed overhead)

Persistent entries:     N  (stream records)
                      + N  (nonce guards)
                      + N  (global index slots)
                      + 2S (sender count + first sender slot per unique sender)
                      + 2R (recipient count + first recipient slot per unique recipient)

At worst case (S = R = N):
  Total persistent entries = N + N + N + 2N + 2N = 7N
  Total persistent bytes   ≈ 720 × N
```

### Transaction-level entry limits (Protocol 22)

| Resource | Per-transaction limit |
|----------|---------------------:|
| Read ledger entries | 40 |
| Write ledger entries | 25 |

Pagination implications:

| Operation | Safe max per call |
|-----------|------------------:|
| `get_streams_by_sender(sender)` | ~18 streams (1 counter + 18 slots + 18 records = 37 reads) |
| `get_streams_by_recipient(recipient)` | ~18 streams |
| `get_all_stream_ids(start, limit)` | up to 19 slots per page |
| `batch_create_stream` | 4 streams (1 + 5×4 = 21 writes) |

---

## 7. TTL and Rent Mechanics

### Instance storage

Instance TTL is bumped automatically on **every contract invocation** by `INSTANCE_BUMP_AMOUNT`
ledgers. No explicit `extend_ttl` calls are needed for instance keys.

### Persistent storage

Each persistent entry is created with a default TTL set at write time. The contract invokes
`bump_stream_ttl(stream_id)` to extend the TTL of a stream and its associated index entries.
Entries not periodically extended will eventually be evicted.

#### TTL health classification

| Classification | Remaining ledgers | Recommended action |
|---------------|:-----------------:|-------------------|
| **Healthy** | ≥ 10 000 | No action needed |
| **TTLWarning** | 1 000 – 9 999 | Schedule a bump call soon |
| **AtRisk** | < 1 000 | Call `bump_stream_ttl` immediately |

The contract emits an event when a stream transitions to `TTLWarning` or `AtRisk` (controlled
by the `expiry_win` instance key, §2).

> **Critical:** Evicted persistent entries are permanently lost. An evicted stream record means
> all undrawn tokens are irrecoverable. Operators should monitor stream TTLs, especially for
> long-running vesting schedules.

### Rent cost formula

Soroban charges rent proportional to entry size × ledger count:

```
rent_per_entry ≈ entry_size_bytes × rent_fee_per_byte_per_ledger × ledgers_alive
```

For a single stream (~500 B record + ~220 B in index entries = ~720 B across 7 entries):

```
annual_rent_per_stream ≈ 720 × rent_fee_per_byte_per_ledger × 6_307_200_ledgers_per_year
```

> Check the current `rent_fee_per_byte_per_ledger` on the
> [Stellar fee schedule](https://developers.stellar.org/docs/learn/fundamentals/fees-resource-limits-metering)
> before budgeting — it is a governance-controlled network parameter.

### Rent reduction

- **Completed non-auto-renew streams**: automatically cleaned up on the final `withdraw` call —
  the stream record is deleted, stopping rent accrual.
- **Archiving settled streams**: call `archive_stream(stream_id)` after
  `total_withdrawn == deposit` to remove the record and its index entries, reclaiming ~720 bytes
  of billed storage.
- **Nonce entries**: ~50 bytes each, never auto-cleaned. For high-volume deployments, expired
  nonces can be pruned manually.

See [`docs/storage-rent.md`](./storage-rent.md) for detailed budgeting formulas.

---

## 8. Cleanup Behaviour

### On `withdraw` (stream completes)

When a non-auto-renew stream reaches `end_time` and the recipient calls `withdraw`:

| Effect | Storage change |
|--------|---------------|
| Stream record **deleted** | `remove_stream(env, stream_id)` removes the `u64 → Stream` persistent entry. Rent stops accruing. |
| Sender/recipient index slots **kept** | `("s", addr, idx)` and `("r", addr, idx)` entries remain. Stale slots (pointing to deleted streams) are silently filtered at query time by checking `load_stream` returns `Some`. |
| Nonce guard **kept** | `("n", sender, nonce) → true` persists permanently to prevent stream-ID replay. |
| Global index slot **kept** | `("gi", idx) → stream_id` slot remains to preserve historical ordering. |
| ID counter **unchanged** | Stream IDs leave gaps after deletion; `("gi", ...)` slots may point to deleted streams. |

### On `cancel_stream`

When a sender (or recipient if `allow_recipient_termination`) cancels a stream:

| Effect | Storage change |
|--------|---------------|
| Stream status set to `Cancelled` | The `Stream` record remains in storage with `status: Cancelled`. It is **not** deleted immediately. |
| Tokens split | Earned portion transferred to recipient; remainder returned to sender via token contract calls. |
| New stream for partial cancel | `partial_cancel_stream` writes a new stream record, new index slots, and emits new events. The original stream is kept with `Cancelled` status. |

### On auto-renew

Auto-renew streams are **never deleted** on completion. Instead, `start_time` and `end_time`
are reset for the next cycle. The stream record persists in place with updated timestamps.

### Summary

| Stream state | Stream record | Index slots | Nonce guard | Global slot |
|-------------|:-------------:|:-----------:|:-----------:|:-----------:|
| Active / Paused | Kept | Kept | Kept | Kept |
| Cancelled | Kept (`status=Cancelled`) | Kept | Kept | Kept |
| Completed (non-auto-renew) | **Deleted** | Kept (stale) | Kept | Kept |
| Auto-renewed | Reset in place | Kept | Kept | Kept |

---

## 9. Upgrade Safety

WASM upgrades via `upgrade()` preserve **all** instance and persistent storage entries. New
contract versions must never reinterpret or reuse an existing key for a different type or
semantics, as this silently corrupts state without any on-chain error.

### Reserved key patterns

| Key pattern | Reserved for | Why it must not be reused |
|-------------|-------------|--------------------------|
| Bare `u64` | `Stream` records | Reusing any `u64` key for non-Stream data would corrupt `load_stream` and all stream queries. |
| `Symbol("admin")` | `Address` | Changing the type would make admin auth impossible. |
| `Symbol("paused")` | `bool` | Changing the type would break the global pause check. |
| `Symbol("fee_bps")` | `u32` | Changing the type would silently set fees to an invalid value. |
| `Symbol("treasury")` | `Address` | Changing the type would misroute fee payments. |
| `Symbol("version")` | `String` | Changing the type breaks version checks. |
| `Symbol("stats")` | `Stats` | Changing the `Stats` struct layout without migration corrupts aggregate stats. |
| `("sc", addr)` / `("s", addr, idx)` | Sender index | Any type change breaks `get_streams_by_sender`. |
| `("rc", addr)` / `("r", addr, idx)` | Recipient index | Any type change breaks `get_streams_by_recipient`. |
| `("n", addr, nonce)` | Nonce guard | Deleting or reusing these allows stream-ID replay. |
| `("gi", idx)` | Global index | Reuse would corrupt `get_all_stream_ids` pagination. |
| `("mig", name)` | Migration guard | Deleting these allows migrations to run twice. |

### Rules for adding new keys in an upgrade

1. Choose a **unique Symbol prefix** not listed above and not colliding with any single-letter
   prefixes (`"s"`, `"r"`, `"n"`).
2. **Document the new key in this file** before the PR is merged.
3. Write or update the `("mig", name)` guard if the upgrade requires a one-time data migration.
4. If an existing key's **value struct** gains new fields, ensure old entries deserialise safely
   (add `Option<T>` fields, or default-construct missing fields).
5. Consider whether persistent entries created before the upgrade need explicit TTL bumps after
   the upgrade — `upgrade()` may reset instance TTL but does not touch persistent entries.

---

## 10. Storage Footprint Benchmarks

This section records the number of ledger storage entries each contract instruction reads and
writes. Numbers are measured by the test suite in `contracts/stream/src/storage_bench.rs` and
tracked against the committed baseline in `benches/storage_baseline.json`.

### Baseline Results

| Instruction | Read Entries | Write Entries |
|-------------|:-----------:|:-------------:|
| `create_stream` | 3 | 10 |
| `withdraw` | 4 | 4 |
| `top_up` | 3 | 4 |
| `cancel_stream` | 4 | 5 |
| `partial_cancel_stream` | 3 | 11 |
| `batch_create_stream` (N=5) | 3 | 25 |
| `batch_withdraw` (N=5) | 4 | 8 |
| `get_stream` | 2 | 0 |
| `get_claimable` | 2 | 0 |

### Soroban Protocol 22 Per-Transaction Limits

| Resource | Limit |
|----------|------:|
| Read ledger entries | 40 |
| Write ledger entries | 25 |

### What Each Instruction Touches

#### `create_stream` (3 reads, 10 writes)

**Reads:** instance (`paused`, fee config) + persistent (`nonce`).

**Writes:** persistent (`stream`, `nonce`, sender slot, sender count, recipient slot,
recipient count, global index slot) + token balance entries.

#### `withdraw` (4 reads, 4 writes)

**Reads:** persistent (`stream`) + token balance entries.

**Writes:** persistent (`stream`) + token balance entries.

#### `top_up` (3 reads, 4 writes)

**Reads:** persistent (`stream`) + token balance entries.

**Writes:** persistent (`stream`) + token balance entries.

#### `cancel_stream` (4 reads, 5 writes)

**Reads:** persistent (`stream`) + token balance entries.

**Writes:** persistent (`stream`) + token balance entries (refund to sender + payment to
recipient).

#### `partial_cancel_stream` (3 reads, 11 writes)

**Reads:** persistent (`stream`, sender count, recipient count).

**Writes:** persistent (old `stream`, new `stream`, sender slot, sender count, recipient slot,
recipient count) + token balance entries.

#### `batch_create_stream` N=5 (3 reads, 25 writes)

**Reads:** instance (`paused`) + persistent (sender count, recipient count shared across
iterations).

**Writes:** instance counters + N × (stream, sender slot, sender count, recipient slot,
recipient count). Write entries scale as ~5N + 1. At N=5 this hits the 25-entry write limit
exactly.

#### `batch_withdraw` N=5 (4 reads, 8 writes)

**Reads:** N × (stream + token balance).

**Writes:** N × (stream + token balance). Write entries scale as ~3N.

#### `get_stream` / `get_claimable` (2 reads, 0 writes)

Read-only queries. Reads instance storage (contract metadata) plus one persistent stream entry.

### CI Regression Check

The CI workflow runs `check_storage_baseline_regression` which:

1. Exercises each instruction and measures `read_entries` / `write_entries`.
2. Compares against `benches/storage_baseline.json`.
3. **Fails** if any instruction exceeds its baseline by more than **10 entries** (read or write).

#### Updating the Baseline

When a change intentionally increases storage access (e.g., adding a new index):

```bash
cargo test --package sorostream-stream -- storage_bench::generate_storage_baseline --nocapture
```

Review the updated `benches/storage_baseline.json` and commit it alongside the change.

---

## Related Files

| File | Purpose |
|------|---------|
| [`contracts/stream/src/storage.rs`](../contracts/stream/src/storage.rs) | All storage helpers and key derivation |
| [`contracts/stream/src/types.rs`](../contracts/stream/src/types.rs) | `Stream` struct and supporting types |
| [`contracts/stream/src/storage_bench.rs`](../contracts/stream/src/storage_bench.rs) | Benchmark tests measuring entry counts |
| [`benches/storage_baseline.json`](../benches/storage_baseline.json) | Committed baseline for CI regression |
| [`docs/STORAGE.md`](./STORAGE.md) | Decision guide: when to use each storage tier |
| [`docs/storage-rent.md`](./storage-rent.md) | Rent cost formulas and operator budgeting |
| [`docs/cost-benchmarks.md`](./cost-benchmarks.md) | CPU and memory cost benchmarks |
| [`docs/adr/0003-storage-layout.md`](./adr/0003-storage-layout.md) | ADR: storage design rationale |
| [`docs/adr/0002-stream-id-generation.md`](./adr/0002-stream-id-generation.md) | ADR: stream ID derivation rationale |
