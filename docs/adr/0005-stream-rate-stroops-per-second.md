# ADR-0005: Stream rate represented as i128 stroops per second

## Status

Accepted

## Context

The SoroStream contract computes a `flow_rate` at stream creation and uses it on every withdrawal to calculate the claimable amount (`flow_rate × elapsed_seconds`). We needed to choose a unit and numeric type for this rate.

Key constraints:

1. **Soroban token amounts are `i128` stroops.** Stellar's smallest indivisible unit is the stroop (10⁻⁷ XLM). Soroban's SAC token interface and all native token operations express amounts as `i128` values in stroops (or the equivalent 7-decimal-precision smallest unit for USDC and other SAC tokens).
2. **No floating-point in deterministic WASM.** Soroban smart contracts run in a WASM environment that requires fully deterministic execution across all validating nodes. Floating-point results are platform-dependent and cannot be used.
3. **No native fixed-point type.** The Soroban SDK and the Rust standard library provide no fixed-point decimal type. Any fixed-point scheme must be implemented manually, introducing complexity and mul/div overflow surface.
4. **Ledger timestamps are whole seconds.** `env.ledger().timestamp()` returns a `u64` Unix epoch value with one-second resolution. Sub-second time granularity has no basis in the available time source.
5. **The rate must fit in the `Stream` struct and participate in arithmetic without overflow.** The claimable amount is `flow_rate × elapsed_seconds`; both operands must be bounded to avoid `i128` overflow.

The question is: in what unit should `flow_rate` be stored, and how should it be derived from the user-supplied deposit and duration?

## Decision

Represent `flow_rate` as an `i128` count of stroops emitted per second, computed with integer division:

```
flow_rate = deposit / duration_seconds   // integer division, floors
```

The remainder `deposit % duration_seconds` is retained in the stored `deposit` field but is never paid out through the normal flow path. It is returned to the sender on cancellation or stream completion.

All vesting arithmetic uses `checked_mul` and `checked_add` to guard against overflow:

```rust
let claimable = flow_rate.checked_mul(elapsed as i128)
                         .expect("overflow in claimable calculation");
```

The choice of `i128` is a direct consequence of ADR-0001: all token amounts in the contract are `i128` to match the Soroban token interface. Using any other type for `flow_rate` would require conversions at every withdrawal and transfer call.

## Alternatives considered

### Fixed-point decimal (e.g., 18 decimal places)

Scaling `flow_rate` by 10¹⁸ would retain more precision for low-value streams. Rejected because:

- Soroban provides no native fixed-point type. A custom implementation adds significant complexity and new overflow risk in multiplication (two scaled `i128` values multiplied together easily overflow `i128`).
- All token balances in the ecosystem are plain `i128` stroops. Storing a scaled rate internally would require converting back to plain stroops on every `transfer` call, introducing conversion noise at the most critical external boundary.

### Floating-point (`f64`)

`f64` would allow fractional stroops per second. Rejected because Soroban's WASM runtime does not guarantee deterministic `f64` results across different hardware and runtime implementations. Non-deterministic execution violates consensus requirements — two validators computing different claimable amounts from the same inputs would break the network.

### Sub-second granularity (stroops per millisecond or microsecond)

Finer time granularity would reduce rounding error for short-duration streams. Rejected because:

- `env.ledger().timestamp()` has one-second resolution. There is no sub-second time source in Soroban.
- Storing a per-millisecond rate when time only advances in whole seconds gives a false sense of precision: the computed claimable amount would still only change once per second.

### Per-minute or per-hour rate

A larger time unit reduces the risk that `flow_rate` rounds to zero for low-value streams. Rejected because:

- Per-second is the natural expression for real-time payment ("salary per second," "subscription fee per second"). Presenting per-minute rates in UIs requires an additional conversion.
- Per-minute granularity makes sub-minute streams impossible to create, which is unnecessarily restrictive for use cases like micropayment demonstrations or very short grant disbursements.

### Amount-based checkpoints (emit X stroops every N seconds)

Expressing the rate as a (amount, interval) pair offers more flexibility for irregular schedules. Rejected because:

- Continuous constant-rate streams should be simple. The checkpoint model is the right abstraction for step-vesting and tranche-based disbursements, which are handled by a separate contract design outside this ADR's scope.
- A checkpoint-based rate would complicate the claimable calculation from `flow_rate × elapsed` to a division-then-multiplication, adding gas cost and code complexity for the common case.

## Consequences

### Positive

- **Interface consistency.** `flow_rate` is an `i128` stroop value, identical in type to every other amount field in the contract and to the arguments expected by `token::Client::transfer`. No casts required.
- **Deterministic and gas-efficient.** Integer arithmetic is fully deterministic, cheaper than any fixed-point scheme, and straightforwardly verifiable.
- **Formal verification.** Kani proofs can exhaustively check that `flow_rate × elapsed` stays within `i128` bounds for all valid stream parameters.
- **Bounded dust.** The unstreamed remainder `deposit % duration_seconds` is strictly less than `duration_seconds` stroops. For any stream longer than 10 million seconds (~115 days), the dust is less than one full token unit and is negligible in practice. It is never lost — it is refunded on cancel or completion.

### Negative

- **Minimum deposit constraint.** For `flow_rate` to be non-zero, `deposit` must be at least `duration_seconds`. For a 1-year stream (~31.5 million seconds), the minimum deposit is ~31.5 million stroops (~3.15 USDC). Very small deposits over long durations produce a `ZeroFlowRate` error at creation.
- **Integer rounding favors the sender.** The last fractional stroop is never paid through the stream; it rounds toward zero (i.e., toward the sender). Recipients always receive at most `floor(deposit / duration_seconds) × elapsed_seconds` stroops, not the exact pro-rata share. This difference is at most `duration_seconds - 1` stroops total over the life of the stream.
- **Stroop-native UX burden.** Callers and UIs must express deposit amounts in stroops, not in human-readable token units (e.g., `3_150_000` stroops, not `0.315 USDC`). Frontend clients are responsible for converting between display units and stroops before calling the contract.

### Neutral

- `flow_rate` is computed once at stream creation and stored in the `Stream` struct. It is not recomputed on each withdrawal, so changing the deposit (via `top_up`) requires recalculating `flow_rate` and updating the stored value at that point.
- The theoretical overflow ceiling for the claimable calculation is `i128::MAX / max_flow_rate`. At a flow rate of 10⁹ stroops/second (100 XLM/s), overflow would occur after ~10²⁹ seconds — not a practical constraint.
- The maximum deposit expressible at a 1-year duration is approximately `i128::MAX / 3.15×10⁷ ≈ 10²⁸` stroops, also not a real constraint.
