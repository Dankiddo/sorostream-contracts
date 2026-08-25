//! # SoroStream Contract Interface
//!
//! Defines the formal trait interface for the SoroStream payment streaming contract.
//! The `#[contractclient]` attribute generates a type-safe SDK client struct.

use soroban_sdk::{contractclient, Address, Bytes, BytesN, Env, String, Vec};

use crate::errors::StreamError;
use crate::types::{AuditEntry, Stats, Stream, StreamHealth, VestingCurve, VestingTranche};

#[contractclient(name = "SoroStreamClient")]
pub trait SoroStreamInterface {
    /// Initialises the contract, setting the admin address and a human-readable
    /// version string. Must be called exactly once after deployment.
    ///
    /// # Errors
    /// - `AlreadyInitialized` if the contract has already been initialised.
    fn initialize(env: Env, admin: Address, version: String) -> Result<(), StreamError>;

    /// Returns the current admin address.
    ///
    /// # Errors
    /// - `NotInitialized` if `initialize` has not yet been called.
    fn get_admin(env: Env) -> Result<Address, StreamError>;

    /// Returns the current contract version string set during `initialize` or `migrate`.
    ///
    /// # Errors
    /// - `NotInitialized` if `initialize` has not yet been called.
    fn get_version(env: Env) -> Result<String, StreamError>;

    /// Replaces the admin address with `new_admin`. Only the current admin may call this.
    ///
    /// # Errors
    /// - `NotInitialized` if `initialize` has not yet been called.
    /// - `NotAuthorized` if the caller is not the current admin.
    fn set_admin(env: Env, new_admin: Address) -> Result<(), StreamError>;

    /// Pauses the contract in an emergency, blocking all mutating instructions.
    /// Only the admin or guardian may call this.
    ///
    /// # Errors
    /// - `NotAuthorized` if the caller is neither admin nor guardian.
    fn emergency_pause(env: Env) -> Result<(), StreamError>;

    /// Resumes the contract after an emergency pause.
    /// Only the admin or governance address may call this.
    ///
    /// # Errors
    /// - `NotAuthorized` if the caller is neither admin nor governance.
    fn emergency_resume(env: Env) -> Result<(), StreamError>;

    /// Returns `true` if the contract is currently paused.
    fn is_paused(env: Env) -> bool;

    /// Upgrades the contract WASM to the supplied hash. Only the admin may call this.
    ///
    /// # Errors
    /// - `NotAuthorized` if the caller is not the admin.
    fn upgrade(env: Env, new_wasm_hash: BytesN<32>) -> Result<(), StreamError>;

    /// Sets the global maximum number of concurrent streams allowed across the contract.
    /// Only the admin may call this.
    ///
    /// # Errors
    /// - `NotAuthorized` if the caller is not the admin.
    fn set_max_streams(env: Env, max_streams: u32) -> Result<(), StreamError>;

    /// Sets a per-sender concurrent stream limit override for a specific address.
    /// Only the admin may call this.
    ///
    /// # Errors
    /// - `NotAuthorized` if the caller is not the admin.
    fn set_sender_stream_limit(env: Env, sender: Address, limit: u32) -> Result<(), StreamError>;

    /// Creates a new payment stream and locks `amount` tokens from `sender`.
    ///
    /// Tokens stream linearly from `sender` to `recipient` over `duration_seconds`.
    /// No tokens are claimable until `cliff_seconds` have elapsed from the start.
    ///
    /// # Parameters
    /// - `sender` — the address funding the stream (must authorise this call)
    /// - `recipient` — the beneficiary who will receive the streamed tokens
    /// - `token` — SAC-compatible token contract address (e.g. USDC)
    /// - `amount` — total token deposit in stroops; must be > 0
    /// - `duration_seconds` — stream length in seconds; must be within configured min/max
    /// - `cliff_seconds` — seconds after start before any withdrawal is allowed (≤ duration)
    /// - `nonce` — caller-supplied uniqueness value; the `(sender, nonce)` pair must be unused
    /// - `auto_renew` — if `true`, the stream restarts automatically upon natural completion
    /// - `lock_until` — timestamp before which withdrawals are blocked (0 = no lock)
    /// - `allow_recipient_termination` — if `true`, recipient may call `recipient_terminate`
    /// - `holdback_amount` — optional escrow portion withheld from streaming (0 = none)
    /// - `withdrawal_steps` — optional number of evenly-spaced step boundaries (`None` = free-form)
    /// - `min_withdrawal_amount` — optional minimum claimable floor (`None` = no minimum)
    ///
    /// # Returns
    /// The newly assigned `stream_id`.
    ///
    /// # Errors
    /// - `ZeroAmount` if `amount <= 0`
    /// - `InvalidDuration` if duration is zero or outside configured bounds
    /// - `InvalidCliff` if `cliff_seconds > duration_seconds`
    /// - `ZeroFlowRate` if `amount / duration_seconds == 0`
    /// - `DuplicateStream` if `(sender, nonce)` already exists
    /// - `ContractPaused` if the contract is paused
    /// - `AddressBlocked` if sender or recipient is on the blocklist
    /// - `RecipientNotWhitelisted` if whitelist is enabled and recipient is not listed
    /// - `RateLimitExceeded` if sender has hit the creation rate limit
    fn create_stream(
        env: Env,
        sender: Address,
        recipient: Address,
        token: Address,
        amount: i128,
        duration_seconds: u64,
        cliff_seconds: u64,
        nonce: u64,
        auto_renew: bool,
        lock_until: u64,
        allow_recipient_termination: bool,
        holdback_amount: i128,
        withdrawal_steps: Option<u32>,
        min_withdrawal_amount: Option<i128>,
    ) -> Result<u64, StreamError>;

    /// Creates a new payment stream where the recipient is resolved from a Stellar
    /// federation name instead of a raw address.
    ///
    /// The federation name must have been previously registered via `register_federation`.
    /// All other parameters behave identically to `create_stream`.
    ///
    /// # Errors
    /// - All errors from `create_stream` apply.
    /// - `StreamNotFound` (repurposed) if the federation name is not registered.
    fn create_stream_with_federation(
        env: Env,
        sender: Address,
        federation_name: String,
        token: Address,
        amount: i128,
        duration_seconds: u64,
        cliff_seconds: u64,
        nonce: u64,
        auto_renew: bool,
        lock_until: u64,
        allow_recipient_termination: bool,
    ) -> Result<u64, StreamError>;

    /// Creates a step-vesting (tranche-based) stream using an explicit unlock schedule.
    ///
    /// Instead of a continuous flow rate, tokens release atomically at each tranche's
    /// `unlock_time`. The sum of all tranche amounts must equal `deposit`.
    ///
    /// # Parameters
    /// - `tranches` — ordered list of `(unlock_time, amount)` pairs; must be non-empty
    ///   and sum to `deposit`
    /// - `oracle` — optional oracle address for price-deviation checks
    /// - `max_price_deviation_bps` — max allowed price deviation in basis points (ignored if `oracle` is `None`)
    ///
    /// # Errors
    /// - `InvalidTranches` if the tranche list is empty or amounts don't sum to `deposit`
    /// - All other errors from `create_stream` apply.
    fn create_stream_with_schedule(
        env: Env,
        sender: Address,
        recipient: Address,
        token: Address,
        deposit: i128,
        tranches: Vec<VestingTranche>,
        nonce: u64,
        lock_until: u64,
        allow_recipient_termination: bool,
        oracle: Option<Address>,
        max_price_deviation_bps: u32,
    ) -> Result<u64, StreamError>;

    /// Creates a stream with a custom vesting curve (e.g. time-decay).
    ///
    /// All parameters are identical to `create_stream`, except `curve` replaces the
    /// default `VestingCurve::Linear` release schedule.
    ///
    /// # Parameters
    /// - `curve` — the `VestingCurve` variant controlling token release shape
    ///
    /// # Errors
    /// - All errors from `create_stream` apply.
    fn create_stream_with_curve(
        env: Env,
        sender: Address,
        recipient: Address,
        token: Address,
        amount: i128,
        duration_seconds: u64,
        cliff_seconds: u64,
        nonce: u64,
        auto_renew: bool,
        lock_until: u64,
        allow_recipient_termination: bool,
        curve: VestingCurve,
    ) -> Result<u64, StreamError>;

    /// Registers a Stellar federation name mapping to a Stellar address.
    /// Only the admin may call this.
    ///
    /// # Errors
    /// - `NotAuthorized` if the caller is not the admin.
    fn register_federation(env: Env, admin: Address, federation_name: String, stellar_address: Address) -> Result<(), StreamError>;

    /// Removes a previously registered federation name mapping.
    /// Only the admin may call this.
    ///
    /// # Errors
    /// - `NotAuthorized` if the caller is not the admin.
    fn unregister_federation(env: Env, admin: Address, federation_name: String) -> Result<(), StreamError>;

    /// Resolves a Stellar federation name to the registered Stellar address.
    ///
    /// # Errors
    /// - `StreamNotFound` (repurposed) if the federation name is not registered.
    fn resolve_federation(env: Env, federation_name: String) -> Result<Address, StreamError>;

    /// Releases the holdback escrow amount to the recipient.
    /// Only the stream sender (or their delegate) may call this.
    ///
    /// # Errors
    /// - `StreamNotFound` if the stream does not exist.
    /// - `NotSender` if the caller is not the sender or their delegate.
    /// - `ZeroAmount` if the stream has no holdback configured.
    fn release_holdback(env: Env, stream_id: u64, caller: Address) -> Result<(), StreamError>;

    /// Claws back the holdback escrow to the sender before the recipient claims it.
    /// Only the stream sender (or their delegate) may call this.
    ///
    /// # Errors
    /// - `StreamNotFound` if the stream does not exist.
    /// - `NotSender` if the caller is not the sender or their delegate.
    /// - `ZeroAmount` if the stream has no holdback configured.
    fn claw_back_holdback(env: Env, stream_id: u64, caller: Address) -> Result<(), StreamError>;

    /// Sets the global withdrawal cooldown period in seconds.
    /// Recipients must wait at least `cooldown_seconds` between successive withdrawals.
    /// Only the admin may call this.
    ///
    /// # Errors
    /// - `NotAuthorized` if the caller is not the admin.
    fn set_withdrawal_cooldown(env: Env, admin: Address, cooldown_seconds: u64) -> Result<(), StreamError>;

    /// Enables or disables the recipient whitelist globally.
    /// When enabled, only whitelisted recipients can receive streams.
    /// Only the admin may call this.
    ///
    /// # Errors
    /// - `NotAuthorized` if the caller is not the admin.
    fn set_whitelist_enabled(env: Env, admin: Address, enabled: bool) -> Result<(), StreamError>;

    /// Adds `recipient` to the whitelist, allowing them to receive streams
    /// when the whitelist is enabled. Only the admin may call this.
    ///
    /// # Errors
    /// - `NotAuthorized` if the caller is not the admin.
    fn add_to_whitelist(env: Env, admin: Address, recipient: Address) -> Result<(), StreamError>;

    /// Removes `recipient` from the whitelist. Only the admin may call this.
    ///
    /// # Errors
    /// - `NotAuthorized` if the caller is not the admin.
    fn remove_from_whitelist(env: Env, admin: Address, recipient: Address) -> Result<(), StreamError>;

    /// Updates the on-chain metadata blob for an existing stream.
    /// Only the stream sender (or their delegate) may call this.
    ///
    /// # Errors
    /// - `StreamNotFound` if the stream does not exist.
    /// - `NotSender` if the caller is not the sender or their delegate.
    fn update_metadata(env: Env, sender: Address, stream_id: u64, metadata: Bytes) -> Result<(), StreamError>;

    /// Cancels the auto-renew flag for a stream so it does not restart on completion.
    /// Only the stream sender (or their delegate) may call this.
    ///
    /// # Errors
    /// - `StreamNotFound` if the stream does not exist.
    /// - `NotSender` if the caller is not the sender or their delegate.
    fn cancel_auto_renew(env: Env, sender: Address, stream_id: u64) -> Result<(), StreamError>;

    /// Claims all currently unlocked tokens for the recipient of `stream_id`.
    ///
    /// Transfers the claimable balance to `recipient` and updates the stream's
    /// `last_withdraw_time`. Enforces cliff, cooldown, step boundaries, and
    /// minimum withdrawal amount where applicable.
    ///
    /// # Errors
    /// - `StreamNotFound` if the stream does not exist.
    /// - `NotRecipient` if the caller is not the stream recipient.
    /// - `StreamNotActive` if the stream is not in `Active` status.
    /// - `ZeroAmount` if there is nothing currently claimable.
    /// - `WithdrawalCooldownActive` if the cooldown window has not elapsed.
    /// - `NextStepNotReached` if the next step boundary has not been reached.
    /// - `AmountBelowMinimum` if claimable is below `min_withdrawal_amount`.
    /// - `ContractPaused` if the contract is globally paused.
    /// - `StreamLocked` if a reentrancy guard is held.
    fn withdraw(env: Env, stream_id: u64, recipient: Address) -> Result<(), StreamError>;

    /// Cancels an active stream, sending the recipient their earned tokens and
    /// refunding the remainder to the sender.
    ///
    /// Only the stream sender (or their delegate) may call this.
    ///
    /// # Errors
    /// - `StreamNotFound` if the stream does not exist.
    /// - `NotSender` if the caller is not the sender or their delegate.
    /// - `StreamNotActive` if the stream is not in `Active` status.
    /// - `ContractPaused` if the contract is globally paused.
    fn cancel_stream(env: Env, stream_id: u64, sender: Address) -> Result<(), StreamError>;

    /// Transfers the recipient rights of a stream to `new_recipient`.
    /// Only the current recipient may call this.
    ///
    /// # Errors
    /// - `StreamNotFound` if the stream does not exist.
    /// - `NotRecipient` if the caller is not the current recipient.
    /// - `StreamNonTransferable` if the stream was created as non-transferable.
    /// - `AddressBlocked` if `new_recipient` is on the blocklist.
    fn transfer_recipient(env: Env, stream_id: u64, current_recipient: Address, new_recipient: Address) -> Result<(), StreamError>;

    /// Partially cancels a stream by removing `cancel_amount` from the remaining deposit.
    ///
    /// Refunds `cancel_amount` to the sender and creates a new, smaller continuation
    /// stream for the remaining balance. Only the sender (or their delegate) may call this.
    ///
    /// # Returns
    /// The `stream_id` of the newly created continuation stream.
    ///
    /// # Errors
    /// - `StreamNotFound` if the stream does not exist.
    /// - `NotSender` if the caller is not the sender or their delegate.
    /// - `InvalidPartialCancel` if `cancel_amount >= remaining` or the remainder
    ///   would be less than one flow-rate unit.
    fn partial_cancel_stream(env: Env, stream_id: u64, sender: Address, cancel_amount: i128) -> Result<u64, StreamError>;

    /// Adds `amount` tokens to an existing stream, extending its end time proportionally.
    ///
    /// The supplied `token` must match the stream's original token.
    ///
    /// # Errors
    /// - `StreamNotFound` if the stream does not exist.
    /// - `NotSender` if the caller is not the sender or their delegate.
    /// - `StreamNotActive` if the stream is not in `Active` status.
    /// - `TokenMismatch` if `token != stream.token`.
    /// - `ZeroAmount` if `amount <= 0`.
    fn top_up(env: Env, stream_id: u64, sender: Address, token: Address, amount: i128) -> Result<(), StreamError>;

    /// Allows the recipient to voluntarily terminate the stream early.
    ///
    /// The recipient receives all tokens earned up to the current moment;
    /// the sender is refunded the remainder. Requires the stream to have been
    /// created with `allow_recipient_termination = true`.
    ///
    /// # Errors
    /// - `StreamNotFound` if the stream does not exist.
    /// - `NotRecipient` if the caller is not the recipient.
    /// - `NotAuthorized` if `allow_recipient_termination` is `false`.
    /// - `StreamNotActive` if the stream is not in `Active` status.
    fn recipient_terminate(env: Env, stream_id: u64, recipient: Address) -> Result<(), StreamError>;

    /// Returns the full `Stream` struct for the given `stream_id`.
    ///
    /// # Errors
    /// - `StreamNotFound` if no stream with this ID exists.
    fn get_stream(env: Env, stream_id: u64) -> Result<Stream, StreamError>;

    /// Returns a paginated list of all stream IDs ever created.
    ///
    /// - `start` — zero-based index into the global stream list to begin from
    /// - `limit` — maximum number of IDs to return
    fn get_all_stream_ids(env: Env, start: u32, limit: u32) -> Vec<u64>;

    /// Returns the number of tokens currently claimable by the recipient of `stream_id`.
    ///
    /// This is a read-only call; it does not modify state or transfer tokens.
    ///
    /// # Errors
    /// - `StreamNotFound` if no stream with this ID exists.
    fn get_claimable(env: Env, stream_id: u64) -> Result<i128, StreamError>;

    /// Returns `true` if `address` is the sender or recipient of the given stream.
    ///
    /// # Errors
    /// - `StreamNotFound` if no stream with this ID exists.
    fn is_participant(env: Env, stream_id: u64, address: Address) -> Result<bool, StreamError>;

    /// Returns a paginated list of all streams (in any status) created by `sender`.
    ///
    /// - `start` — zero-based offset into the sender's stream list
    /// - `limit` — maximum number of streams to return
    fn get_streams_by_sender(env: Env, sender: Address, start: u32, limit: u32) -> Vec<Stream>;

    /// Returns a paginated list of all streams (in any status) for which `recipient` is
    /// the beneficiary.
    ///
    /// - `start` — zero-based offset into the recipient's stream list
    /// - `limit` — maximum number of streams to return
    fn get_streams_by_recipient(env: Env, recipient: Address, start: u32, limit: u32) -> Vec<Stream>;

    /// Returns all currently active streams created by `sender`.
    fn get_active_streams_by_sender(env: Env, sender: Address) -> Vec<Stream>;

    /// Returns all currently active streams where `recipient` is the beneficiary.
    fn get_active_streams_by_recipient(env: Env, recipient: Address) -> Vec<Stream>;

    /// Simulates the claimable amount for `stream_id` at a hypothetical `query_time`
    /// without modifying any state. Useful for building unlock schedule UIs.
    ///
    /// # Errors
    /// - `StreamNotFound` if no stream with this ID exists.
    fn simulate_claimable(env: Env, stream_id: u64, query_time: u64) -> Result<i128, StreamError>;

    /// Pauses an active stream, stopping token accrual. Only the sender may call this.
    ///
    /// # Errors
    /// - `StreamNotFound` if no stream with this ID exists.
    /// - `NotSender` if the caller is not the sender.
    /// - `StreamNotActive` if the stream is not currently active.
    fn pause_stream(env: Env, stream_id: u64, sender: Address) -> Result<(), StreamError>;

    /// Resumes a previously paused stream. Only the sender may call this.
    ///
    /// # Errors
    /// - `StreamNotFound` if no stream with this ID exists.
    /// - `NotSender` if the caller is not the sender.
    /// - `StreamNotPaused` if the stream is not currently paused.
    fn resume_stream(env: Env, stream_id: u64, sender: Address) -> Result<(), StreamError>;

    /// Creates multiple streams in a single transaction from one sender to many recipients.
    ///
    /// All arrays (`recipients`, `amounts`, `tokens`, `lock_untils`) must have the same
    /// length; a single `duration_seconds` and `auto_renew` apply to every stream.
    /// A unique `nonce` is derived for each sub-stream from the base `nonce` and index.
    ///
    /// # Returns
    /// A vector of newly created stream IDs, one per recipient, in order.
    ///
    /// # Errors
    /// - `BatchLengthMismatch` if the input arrays have different lengths.
    /// - All errors from `create_stream` apply to individual sub-streams.
    fn batch_create_stream(
        env: Env,
        sender: Address,
        recipients: Vec<Address>,
        amounts: Vec<i128>,
        tokens: Vec<Address>,
        duration_seconds: u64,
        auto_renew: bool,
        lock_untils: Vec<u64>,
        nonce: u64,
    ) -> Result<Vec<u64>, StreamError>;

    /// Returns the current nonce counter for `sender`, which equals the number of
    /// streams they have ever created. Used by clients to derive fresh nonces.
    fn get_nonce(env: Env, sender: Address) -> u64;

    /// Withdraws from multiple streams in a single transaction.
    ///
    /// Returns a vector of claimed amounts, one per stream ID in order.
    /// Individual stream failures are surfaced as errors on the respective entry.
    ///
    /// # Errors
    /// - `NotRecipient` if the caller is not the recipient of any stream in the list.
    fn batch_withdraw(env: Env, stream_ids: Vec<u64>, recipient: Address) -> Result<Vec<i128>, StreamError>;

    /// Cancels multiple streams in a single transaction.
    ///
    /// Returns a vector of per-stream results. Errors on individual streams do not
    /// abort the entire batch.
    ///
    /// # Errors
    /// - `NotSender` if the caller is not the sender for any stream in the list.
    fn batch_cancel_stream(env: Env, stream_ids: Vec<u64>, sender: Address) -> Result<Vec<Result<(), StreamError>>, StreamError>;

    /// Sets the global protocol fee in basis points applied on each withdrawal.
    /// Only the admin may call this. Use `propose_fee_change` for a time-locked update.
    ///
    /// # Errors
    /// - `NotAuthorized` if the caller is not the admin.
    fn set_protocol_fee(env: Env, fee_bps: u32) -> Result<(), StreamError>;

    /// Proposes a time-locked fee change. The change becomes executable after the
    /// timelock elapses. Only the admin may call this.
    ///
    /// # Errors
    /// - `NotAuthorized` if the caller is not the admin.
    fn propose_fee_change(env: Env, admin: Address, new_fee_bps: u32) -> Result<(), StreamError>;

    /// Executes a previously proposed fee change after its timelock has expired.
    ///
    /// # Errors
    /// - `NotAuthorized` if no pending proposal exists or the timelock has not elapsed.
    fn execute_fee_change(env: Env) -> Result<(), StreamError>;

    /// Sets the treasury address that receives collected protocol fees.
    /// Only the admin may call this.
    ///
    /// # Errors
    /// - `NotAuthorized` if the caller is not the admin.
    fn set_treasury_address(env: Env, treasury: Address) -> Result<(), StreamError>;

    /// Returns the current protocol fee in basis points and the treasury address (if set).
    fn get_protocol_fee_info(env: Env) -> (u32, Option<Address>);

    /// Returns aggregate contract statistics: total streams, active streams, total volume.
    fn get_stats(env: Env) -> Stats;

    /// Recomputes and persists contract statistics by scanning all streams.
    /// Only the admin may call this. Use after migrations or data corrections.
    ///
    /// # Errors
    /// - `NotAuthorized` if the caller is not the admin.
    fn recalibrate_stats(env: Env, admin: Address) -> Result<(), StreamError>;

    /// Returns the current minimum allowed stream duration in seconds.
    fn min_duration(env: Env) -> u64;

    /// Sets the minimum allowed stream duration in seconds. Only the admin may call this.
    fn set_min_duration(env: Env, admin: Address, seconds: u64);

    /// Returns the current maximum allowed stream duration in seconds.
    fn max_duration(env: Env) -> u64;

    /// Sets the maximum allowed stream duration in seconds. Only the admin may call this.
    fn set_max_duration(env: Env, admin: Address, seconds: u64);

    /// Returns the maximum allowed future start-time offset in seconds (default: 365 days).
    fn max_future_start_offset(env: Env) -> u64;

    /// Sets the maximum allowed future start-time offset in seconds.
    /// Only the admin may call this.
    fn set_max_future_start_offset(env: Env, admin: Address, offset_seconds: u64);

    /// Creates a payment stream with a caller-supplied `start_time`.
    ///
    /// `start_time` must satisfy `now <= start_time <= now + max_future_start_offset`.
    /// Returns [`StreamError::InvalidStartTime`] for past timestamps and
    /// [`StreamError::StartTimeTooFar`] when the offset limit is exceeded.
    #[allow(clippy::too_many_arguments)]
    fn create_stream_scheduled(
        env: Env,
        sender: Address,
        recipient: Address,
        token: Address,
        amount: i128,
        duration_seconds: u64,
        start_time: u64,
        cliff_seconds: u64,
        nonce: u64,
        auto_renew: bool,
        lock_until: u64,
        allow_recipient_termination: bool,
        holdback_amount: i128,
    ) -> Result<u64, StreamError>;

    /// Runs a one-time migration step after a WASM upgrade. Admin-gated and idempotent.
    ///
    /// Transitions the contract from `from_version` to `to_version`, applying any
    /// necessary storage layout changes. Returns `MigrationAlreadyApplied` if this
    /// version transition has already been executed.
    ///
    /// # Errors
    /// - `NotAuthorized` if the caller is not the admin.
    /// - `MigrationAlreadyApplied` if this migration step has already ran.
    fn migrate(env: Env, from_version: String, to_version: String) -> Result<(), StreamError>;

    /// Returns the admin audit log — a chronological list of admin actions with
    /// their parameters, timestamps, and the admin address that performed them.
    fn get_admin_log(env: Env) -> Vec<AuditEntry>;

    /// Archives a fully settled stream, removing it from active storage.
    ///
    /// A stream can only be archived after all tokens have been disbursed (i.e. the
    /// stream is in `Completed` or `Cancelled` status and `total_withdrawn == deposit`).
    ///
    /// # Errors
    /// - `StreamNotFound` if the stream does not exist.
    /// - `StreamNotSettled` if the stream has not been fully settled yet.
    fn archive_stream(env: Env, stream_id: u64, caller: Address) -> Result<(), StreamError>;

    /// Marks a stream as `Expired` once its `end_time` has passed.
    ///
    /// Can be called by anyone; transitions the stream from `Active` or `Paused`
    /// to `Expired` and starts the grace period countdown.
    ///
    /// # Errors
    /// - `StreamNotFound` if the stream does not exist.
    /// - `StreamNotActive` if the stream is neither active nor paused.
    fn mark_expired(env: Env, stream_id: u64) -> Result<(), StreamError>;

    /// Extends the persistent storage TTL for the given stream to prevent eviction.
    ///
    /// Can be called by anyone. Emits a `TtlBumped` event with the new expiry ledger.
    ///
    /// # Errors
    /// - `StreamNotFound` if the stream does not exist.
    fn bump_stream_ttl(env: Env, stream_id: u64) -> Result<(), StreamError>;

    // ── Issue #300: Per-token stream cap ────────────────────────────────────

    /// Sets the maximum number of concurrent active streams allowed per token.
    /// Only the admin may call this.
    ///
    /// # Errors
    /// - `NotAuthorized` if the caller is not the admin.
    fn set_max_streams_per_token(env: Env, max: u32) -> Result<(), StreamError>;

    /// Returns the current maximum concurrent active streams per token.
    fn get_max_streams_per_token(env: Env) -> u32;

    // ── Issue #284: Address blocklist ────────────────────────────────────────

    /// Adds `addr` to the blocklist, preventing it from participating in any stream.
    /// Only the admin may call this.
    ///
    /// # Errors
    /// - `NotAuthorized` if the caller is not the admin.
    fn add_to_blocklist(env: Env, addr: Address) -> Result<(), StreamError>;

    /// Removes `addr` from the blocklist. Only the admin may call this.
    ///
    /// # Errors
    /// - `NotAuthorized` if the caller is not the admin.
    fn remove_from_blocklist(env: Env, addr: Address) -> Result<(), StreamError>;

    /// Returns `true` if `addr` is currently on the blocklist.
    fn is_blocked(env: Env, addr: Address) -> bool;

    // ── Issue #282: Grace period & recovery ─────────────────────────────────

    /// Sets the grace period duration in ledgers applied after a stream expires.
    ///
    /// During the grace period the recipient can still withdraw; only after it
    /// elapses can the sender call `recover_expired`. Only the admin may call this.
    ///
    /// # Errors
    /// - `NotAuthorized` if the caller is not the admin.
    fn set_grace_period_ledgers(env: Env, ledgers: u32) -> Result<(), StreamError>;

    /// Returns the current grace period duration in ledgers.
    fn get_grace_period_ledgers(env: Env) -> u32;

    /// Recovers the remaining balance of an expired stream back to the sender
    /// after the grace period has elapsed.
    ///
    /// # Errors
    /// - `StreamNotFound` if the stream does not exist.
    /// - `NotSender` if the caller is not the stream sender.
    /// - `GracePeriodActive` if the grace period has not yet elapsed.
    /// - `StreamNotComplete` if the stream has not been marked as expired.
    fn recover_expired(env: Env, stream_id: u64, sender: Address) -> Result<(), StreamError>;

    /// Sweeps multiple expired streams in a single transaction, removing them from
    /// storage. Can be called by anyone after the grace period.
    ///
    /// # Errors
    /// - `GracePeriodActive` if any stream's grace period has not elapsed.
    fn sweep_expired(env: Env, stream_ids: Vec<u64>) -> Result<(), StreamError>;

    /// Adds `addr` to the fee exemption list so they are not charged protocol fees.
    /// Only the admin may call this.
    ///
    /// # Errors
    /// - `NotAuthorized` if the caller is not the admin.
    fn add_fee_exempt(env: Env, addr: Address) -> Result<(), StreamError>;

    /// Removes `addr` from the fee exemption list. Only the admin may call this.
    ///
    /// # Errors
    /// - `NotAuthorized` if the caller is not the admin.
    fn remove_fee_exempt(env: Env, addr: Address) -> Result<(), StreamError>;

    /// Returns `true` if `addr` is on the protocol fee exemption list.
    fn is_fee_exempt(env: Env, addr: Address) -> bool;

    /// Returns the total protocol fees collected (in stroops) for `token`
    /// that have not yet been swept.
    fn get_fees_collected(env: Env, token: Address) -> i128;

    /// Transfers all accumulated protocol fees for `token` to `destination`.
    /// Only the admin or treasury may call this.
    ///
    /// # Errors
    /// - `NotAuthorized` if the caller is not the admin or treasury.
    /// - `ZeroAmount` if there are no fees to sweep.
    fn sweep_fees(env: Env, token: Address, destination: Address) -> Result<(), StreamError>;

    /// Sets the guardian address, which is permitted to call `pause` in emergencies.
    /// Only the admin may call this.
    ///
    /// # Errors
    /// - `NotAuthorized` if the caller is not the admin.
    fn set_guardian(env: Env, guardian: Address) -> Result<(), StreamError>;

    /// Returns the current guardian address, if one has been set.
    fn get_guardian(env: Env) -> Option<Address>;

    /// Sets the governance address, which is permitted to call `unpause`.
    /// Only the admin may call this.
    ///
    /// # Errors
    /// - `NotAuthorized` if the caller is not the admin.
    fn set_governance(env: Env, governance: Address) -> Result<(), StreamError>;

    /// Returns the current governance address, if one has been set.
    fn get_governance(env: Env) -> Option<Address>;

    /// Pauses the contract for a limited duration. Can be called by the guardian.
    ///
    /// # Errors
    /// - `NotAuthorized` if the caller is neither admin nor guardian.
    fn pause(env: Env, guardian: Address) -> Result<(), StreamError>;

    /// Unpauses the contract. Can be called by the governance address or admin.
    ///
    /// # Errors
    /// - `NotAuthorized` if the caller is neither admin nor governance.
    fn unpause(env: Env, governance: Address) -> Result<(), StreamError>;

    /// Returns the ledger timestamp at which the current pause will automatically expire.
    /// Returns 0 if the contract is not paused.
    fn get_pause_expiry(env: Env) -> u64;

    /// Sets the XLM creation fee charged to the sender when creating a new stream.
    ///
    /// - `fee` — fee amount in stroops (0 = disabled)
    /// - `xlm_token` — wrapped XLM SAC token address used to collect the fee
    ///
    /// Only the admin may call this.
    ///
    /// # Errors
    /// - `NotAuthorized` if the caller is not the admin.
    fn set_creation_fee(env: Env, fee: i128, xlm_token: Address) -> Result<(), StreamError>;

    /// Returns the current XLM stream creation fee in stroops (0 = disabled).
    fn get_creation_fee(env: Env) -> i128;

    /// Sets a token-specific protocol fee tier, overriding the global fee for `token`.
    /// Only the admin may call this.
    ///
    /// # Errors
    /// - `NotAuthorized` if the caller is not the admin.
    fn set_token_fee_tier(env: Env, admin: Address, token: Address, fee_bps: u32) -> Result<(), StreamError>;

    /// Removes the token-specific fee tier for `token`, reverting to the global fee.
    /// Only the admin may call this.
    ///
    /// # Errors
    /// - `NotAuthorized` if the caller is not the admin.
    fn remove_token_fee_tier(env: Env, admin: Address, token: Address) -> Result<(), StreamError>;

    /// Returns the effective protocol fee in basis points for `token`.
    /// Returns the token-specific override if set, otherwise the global fee.
    fn get_token_fee_tier(env: Env, token: Address) -> u32;

    /// Returns the metadata URI for `stream_id`, if one has been set.
    fn get_metadata_uri(env: Env, stream_id: u64) -> Option<String>;

    /// Updates the metadata URI for `stream_id`. Only the stream sender may call this.
    ///
    /// Pass `None` to clear the URI. URI must be ≤ 128 bytes and start with
    /// `ipfs://` or `https://`.
    ///
    /// # Errors
    /// - `StreamNotFound` if the stream does not exist.
    /// - `NotSender` if the caller is not the sender.
    /// - `InvalidMetadataUri` if the URI exceeds 128 bytes or has an invalid format.
    fn update_metadata_uri(env: Env, stream_id: u64, sender: Address, new_uri: Option<String>) -> Result<(), StreamError>;

    /// Releases milestone `milestone_index` for `stream_id`, making it claimable
    /// by the recipient. Only the stream sender may call this.
    ///
    /// # Errors
    /// - `StreamNotFound` if the stream does not exist.
    /// - `NotSender` if the caller is not the sender.
    /// - `StreamNotActive` if the stream is not active.
    fn release_milestone(env: Env, stream_id: u64, milestone_index: u32, sender: Address) -> Result<(), StreamError>;

    /// Assigns a delegate address for `stream_id` that can act on behalf of the sender.
    ///
    /// The delegate may call `cancel_stream`, `top_up`, `pause_stream`, and other
    /// sender-gated instructions. Only the stream sender may call this.
    ///
    /// # Errors
    /// - `StreamNotFound` if the stream does not exist.
    /// - `NotSender` if the caller is not the sender.
    fn set_delegate(env: Env, sender: Address, stream_id: u64, delegate: Address) -> Result<(), StreamError>;

    /// Revokes the delegate for `stream_id`. Only the stream sender may call this.
    ///
    /// # Errors
    /// - `StreamNotFound` if the stream does not exist.
    /// - `NotSender` if the caller is not the sender.
    fn revoke_delegate(env: Env, sender: Address, stream_id: u64) -> Result<(), StreamError>;

    /// Returns the current delegate address for `stream_id`, if one has been set.
    fn get_delegate(env: Env, stream_id: u64) -> Option<Address>;

    /// Sets the time window in seconds used for rate-limiting stream creation.
    /// Only the admin may call this.
    ///
    /// # Errors
    /// - `NotAuthorized` if the caller is not the admin.
    fn set_rate_limit_window(env: Env, admin: Address, window_seconds: u64) -> Result<(), StreamError>;

    /// Sets the maximum number of streams a sender may create within one rate-limit window.
    /// Only the admin may call this.
    ///
    /// # Errors
    /// - `NotAuthorized` if the caller is not the admin.
    fn set_rate_limit_max(env: Env, admin: Address, max_creations: u32) -> Result<(), StreamError>;

    /// Adds `address` to the rate-limit exemption list so they bypass creation quotas.
    /// Only the admin may call this.
    ///
    /// # Errors
    /// - `NotAuthorized` if the caller is not the admin.
    fn add_rate_limit_exempt(env: Env, admin: Address, address: Address) -> Result<(), StreamError>;

    /// Removes `address` from the rate-limit exemption list. Only the admin may call this.
    ///
    /// # Errors
    /// - `NotAuthorized` if the caller is not the admin.
    fn remove_rate_limit_exempt(env: Env, admin: Address, address: Address) -> Result<(), StreamError>;

    /// Returns the number of stream creations `address` may still make in the
    /// current rate-limit window. Returns the configured maximum for exempt addresses.
    fn remaining_quota(env: Env, address: Address) -> u32;

    /// Enables or disables the token whitelist globally.
    /// When enabled, only whitelisted tokens may be used in streams.
    /// Only the admin may call this.
    ///
    /// # Errors
    /// - `NotAuthorized` if the caller is not the admin.
    fn set_token_whitelist_enabled(env: Env, admin: Address, enabled: bool) -> Result<(), StreamError>;

    /// Adds `token` to the token whitelist. Only the admin may call this.
    ///
    /// # Errors
    /// - `NotAuthorized` if the caller is not the admin.
    fn add_token_to_whitelist(env: Env, admin: Address, token: Address) -> Result<(), StreamError>;

    /// Removes `token` from the token whitelist. Only the admin may call this.
    ///
    /// # Errors
    /// - `NotAuthorized` if the caller is not the admin.
    fn remove_token_from_whitelist(env: Env, admin: Address, token: Address) -> Result<(), StreamError>;

    /// Configures oracle-based slippage protection for an existing stream.
    ///
    /// Once set, each `withdraw` checks the oracle price and rejects the call
    /// if the deviation from `reference_price` exceeds `max_slippage_bps`.
    ///
    /// # Parameters
    /// - `sender` — must be the stream sender (authorises this call)
    /// - `stream_id` — the stream to configure
    /// - `reference_price` — baseline price to measure deviation against
    /// - `max_slippage_bps` — maximum tolerated deviation in basis points (1–10 000)
    ///
    /// # Errors
    /// - `StreamNotFound` if the stream does not exist.
    /// - `NotSender` if the caller is not the sender.
    /// - `InvalidSlippage` if `max_slippage_bps` is 0 or > 10 000.
    fn set_slippage_params(env: Env, sender: Address, stream_id: u64, reference_price: i128, max_slippage_bps: u32) -> Result<(), StreamError>;

    // ── Feature (a): StreamExpiryWarning ─────────────────────────────────────

    /// Sets the expiry warning window in ledgers. Only admin may call this.
    ///
    /// A `StreamExpiryWarning` event is emitted once per stream during the first
    /// interaction (withdraw, cancel, top_up) that occurs within `window_ledgers`
    /// ledgers of the stream's `end_time`. Default: 17280 (~24 h at 5 s/ledger).
    ///
    /// # Errors
    /// - `InvalidExpiryWindow` if `window_ledgers == 0`.
    fn set_expiry_warning_window(env: Env, window_ledgers: u32) -> Result<(), StreamError>;

    /// Returns the current expiry warning window in ledgers.
    fn get_expiry_warning_window(env: Env) -> u32;

    // ── Feature (b): Sender reputation cap ───────────────────────────────────

    /// Sets the stream cap applied to new (un-promoted) senders. Only admin may call this.
    ///
    /// Senders whose lifetime stream count is below `get_sender_promotion_threshold()`
    /// are limited to at most `cap` concurrent active streams.
    fn set_new_sender_stream_cap(env: Env, cap: u32) -> Result<(), StreamError>;

    /// Returns the current new-sender stream cap.
    fn get_new_sender_stream_cap(env: Env) -> u32;

    /// Sets the promotion threshold. Once a sender's lifetime count reaches this
    /// value the new-sender cap is permanently lifted. Only admin may call this.
    fn set_sender_promotion_threshold(env: Env, threshold: u32) -> Result<(), StreamError>;

    /// Returns the current sender promotion threshold.
    fn get_sender_promotion_threshold(env: Env) -> u32;

    /// Returns the total number of streams ever created by `sender` (lifetime count).
    fn get_sender_lifetime_count(env: Env, sender: Address) -> u32;

    /// Returns `true` if `sender` has crossed the promotion threshold.
    fn is_sender_promoted(env: Env, sender: Address) -> bool;

    // ── Feature (c): Stream redirect ─────────────────────────────────────────

    /// Sets a redirect target for a stream. Only the recipient may call this.
    ///
    /// When a redirect is active, `withdraw` calls will top-up `target_stream_id`
    /// instead of transferring tokens directly to the recipient.
    ///
    /// # Errors
    /// - `NotRecipient` — caller is not this stream's recipient.
    /// - `InvalidRedirectTarget` — target stream does not exist.
    /// - `RedirectRecipientMismatch` — target stream's recipient differs from this stream's.
    /// - `CircularRedirect` — setting this redirect would create a cycle.
    fn set_redirect(env: Env, stream_id: u64, target_stream_id: u64, recipient: Address) -> Result<(), StreamError>;

    /// Clears the redirect target for a stream. Only the recipient may call this.
    fn clear_redirect(env: Env, stream_id: u64, recipient: Address) -> Result<(), StreamError>;

    /// Returns the redirect target stream ID for a stream, if set.
    fn get_redirect(env: Env, stream_id: u64) -> Option<u64>;

    // ── Feature (d): Dual-token streams ──────────────────────────────────────

    /// Creates a dual-token payment stream under a single stream ID.
    ///
    /// Both `token1`/`amount1` and `token2`/`amount2` are locked and vested in lockstep
    /// with the same `start_time`, `end_time`, and cliff. A single `withdraw` distributes
    /// both tokens proportionally. A single `cancel_stream` refunds both.
    ///
    /// # Errors
    /// - `DuplicateTokenInDualStream` if `token1 == token2`.
    /// - `ZeroAmount` if either amount <= 0.
    /// - `ZeroFlowRate` if either `amount / duration_seconds` rounds to 0.
    /// - Standard errors from `create_stream` also apply.
    fn create_dual_stream(
        env: Env,
        sender: Address,
        recipient: Address,
        token1: Address,
        amount1: i128,
        token2: Address,
        amount2: i128,
        duration_seconds: u64,
        cliff_seconds: u64,
        nonce: u64,
        lock_until: u64,
        allow_recipient_termination: bool,
    ) -> Result<u64, StreamError>;

    /// Returns a health snapshot for the given stream's on-chain storage entry.
    ///
    /// This is a read-only instruction — no auth required, callable by anyone.
    /// It reports the current ledger, the stream's `end_time`, the number of
    /// ledgers remaining before the persistent storage entry is evicted, and a
    /// derived health classification.
    ///
    /// ## Health thresholds
    /// | Remaining ledgers | Status       |
    /// |-------------------|--------------|
    /// | >= 10,000         | `Healthy`    |
    /// | 1,000 – 9,999     | `TTLWarning` |
    /// | < 1,000           | `AtRisk`     |
    ///
    /// # Parameters
    /// * `stream_id` - The ID of the stream to inspect.
    ///
    /// # Returns
    /// A [`StreamHealth`] struct containing the health snapshot.
    ///
    /// # Errors
    /// Returns `StreamError::StreamNotFound` if no stream with this ID exists.
    fn get_stream_health(env: Env, stream_id: u64) -> Result<StreamHealth, StreamError>;
}
