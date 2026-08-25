use soroban_sdk::contracterror;

/// Custom errors for the SoroStream contract (≤50 variants for Soroban XDR).
#[contracterror]
#[derive(Copy, Clone, Debug, Eq, PartialEq, PartialOrd, Ord)]
#[repr(u32)]
pub enum StreamError {
    /// No stream found with the given stream ID.
    StreamNotFound = 1,
    /// Caller is not the stream recipient.
    NotRecipient = 2,
    /// Caller is not the stream sender.
    NotSender = 3,
    /// Instruction requires the stream to be in `Active` status.
    StreamNotActive = 4,
    /// Amount argument must be greater than zero.
    ZeroAmount = 5,
    /// Duration or fee value is out of the accepted range.
    InvalidDuration = 6,
    /// `cliff_seconds` exceeds `duration_seconds` — cliff cannot be after stream end.
    InvalidCliff = 8,
    /// `initialize` has already been called; the contract is already set up.
    AlreadyInitialized = 9,
    /// Admin has not been set yet — call `initialize` first.
    NotInitialized = 10,
    /// A stream with the same `(sender, nonce)` pair already exists.
    DuplicateStream = 11,
    /// The contract is globally paused; all mutating instructions are rejected.
    ContractPaused = 14,
    /// Arithmetic overflow occurred during a calculation.
    Overflow = 15,
    /// The computed flow rate (`amount / duration`) rounds down to zero.
    ZeroFlowRate = 16,
    /// Input arrays supplied to a batch instruction have different lengths.
    BatchLengthMismatch = 17,
    /// Token supplied to `top_up` does not match the stream's original token.
    TokenMismatch = 18,
    /// The stream's reentrancy guard is currently held — a withdrawal is already in progress.
    StreamLocked = 19,
    /// Caller lacks the required permission to execute this instruction.
    NotAuthorized = 20,
    /// `resume_stream` was called on a stream that is not currently paused.
    StreamNotPaused = 21,
    /// Stream duration is below the configured minimum allowed duration.
    StreamDurationTooShort = 22,
    /// The supplied nonce has already been used or is otherwise invalid.
    InvalidNonce = 25,
    /// This migration step has already been applied and cannot be run again.
    MigrationAlreadyApplied = 26,
    /// `archive_stream` was called before the stream has been fully settled.
    StreamNotSettled = 27,
    /// The withdrawal cooldown period has not yet elapsed since the last withdrawal.
    WithdrawalCooldownActive = 28,
    /// Recipient whitelist is enabled but the recipient is not on the whitelist.
    RecipientNotWhitelisted = 29,
    /// `end_time` is less than or equal to `start_time`.
    InvalidEndTime = 31,
    /// A re-entrant call to `withdraw` was detected and rejected.
    ReentrancyDetected = 34,
    /// Metadata URI exceeds 128 bytes or has an invalid format (must be IPFS or HTTPS).
    InvalidMetadataUri = 35,
    /// Instruction requires the stream to be in `Completed` status.
    StreamNotComplete = 36,
    /// Token whitelist is enabled but the supplied token is not on the approved list.
    TokenNotWhitelisted = 37,
    /// Tranche list is empty, or tranche amounts do not sum to the total deposit.
    InvalidTranches = 38,
    /// Sender has exceeded the stream-creation rate limit for the current window.
    RateLimitExceeded = 41,
    /// Slippage parameters are invalid (e.g. `max_slippage_bps` exceeds 10 000).
    InvalidSlippage = 43,
    /// Stream duration exceeds the configured maximum allowed duration.
    DurationExceedsMax = 44,
    /// Token address is the zero address and cannot be used as a stream token.
    InvalidTokenAddress = 45,
    /// `start_time` is further in the future than `max_future_start_offset` allows.
    StartTimeTooFar = 46,
    /// The deterministically derived stream ID collides with an existing stream.
    IDCollision = 47,
    /// The next withdrawal-step boundary has not yet been reached.
    NextStepNotReached = 48,
    /// The claimable amount is below the stream's `min_withdrawal_amount` floor.
    AmountBelowMinimum = 49,
    /// Expiry warning window must be greater than zero ledgers.
    InvalidExpiryWindow = 50,
    /// New sender has exceeded the concurrent stream cap for un-promoted senders.
    NewSenderStreamCapExceeded = 51,
    /// The redirect target stream does not exist.
    InvalidRedirectTarget = 52,
    /// Setting this redirect would create a circular redirect cycle.
    CircularRedirect = 53,
    /// The redirect target stream has a different recipient than the source stream.
    RedirectRecipientMismatch = 54,
    /// Oracle price deviation exceeds the `max_deviation_bps` threshold.
    PriceDeviationTooHigh = 56,
    /// The per-token concurrent stream count cap has been exceeded.
    TokenStreamCapExceeded = 57,
    /// The address is on the blocklist and cannot participate in streams.
    AddressBlocked = 58,
    /// `transfer_recipient` was called on a stream marked as non-transferable.
    StreamNonTransferable = 59,
    /// The stream's `end_time` has passed but the grace period is still active;
    /// the sender must wait for the grace period to elapse before recovering funds.
    GracePeriodActive = 60,
    /// Stream requires explicit recipient approval before tokens begin to accrue;
    /// the recipient must call `approve_stream` first.
    AwaitingApproval = 61,
    /// `cancel_amount` is greater than or equal to the remaining deposit, or the
    /// remainder after partial cancellation would be less than one flow-rate unit.
    InvalidPartialCancel = 63,
}
