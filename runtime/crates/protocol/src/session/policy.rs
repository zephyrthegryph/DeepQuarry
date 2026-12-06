//! Capture-backed failure, reconnect, and liveness policy for BYOND 516.1687.
//!
//! These types deliberately separate observed behavior from configurable
//! server policy. In particular, the corpus establishes a keepalive-free
//! 300-second lower bound, while offline receiver analysis finds only a
//! caller-supplied socket event-loop wait, not a protocol idle deadline.

use crate::{
    initialization::{HandshakeRejection, HandshakeRejectionReason},
    transport::ServerDisconnectCode,
};

/// What the official server did after a protocol failure.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FailureDisposition {
    /// Reset/close the TCP connection without sending an interactive frame.
    SilentReset,
    /// Send server packet `0x0000` with this reason, then close.
    Disconnect(ServerDisconnectCode),
    /// Send the unencrypted pre-key `0x0000` rejection, then close.
    HandshakeRejection(HandshakeRejection),
    /// Ignore the packet and continue consuming the next sequence.
    DropAndContinue,
}

/// Capture-backed failure classes. Keeping this distinct from parser errors
/// prevents callers from accidentally turning every malformed input into the
/// same on-wire response.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProtocolFailure {
    InvalidHandshakeBaselineLength,
    InvalidHandshakeExtensionLength,
    WrongHandshakeType,
    InvalidPhaseOnePayload,
    UnexpectedPhaseOnePacket,
    UnexpectedPhaseTwoPacket,
    WrongSequence,
    UnknownActivePacket,
    InvalidResourceSelection,
    InvalidRunsubChecksum,
    EarlyCommandOrTopic,
}

/// Reproduce the failure disposition directly observed against DreamDaemon
/// 516.1687. This is a wire-compatibility policy, not a security recommendation.
pub const fn official_516_1687_failure_disposition(failure: ProtocolFailure) -> FailureDisposition {
    match failure {
        ProtocolFailure::InvalidHandshakeBaselineLength => {
            FailureDisposition::HandshakeRejection(HandshakeRejection {
                reason: HandshakeRejectionReason::BaselineTooShort,
                minimum_version: 490,
            })
        }
        ProtocolFailure::InvalidPhaseOnePayload => {
            FailureDisposition::Disconnect(ServerDisconnectCode::InvalidInitialization)
        }
        ProtocolFailure::UnexpectedPhaseTwoPacket | ProtocolFailure::InvalidResourceSelection => {
            FailureDisposition::Disconnect(ServerDisconnectCode::RejectedPacket)
        }
        ProtocolFailure::InvalidRunsubChecksum => {
            FailureDisposition::Disconnect(ServerDisconnectCode::InvalidChecksum)
        }
        ProtocolFailure::EarlyCommandOrTopic => FailureDisposition::DropAndContinue,
        ProtocolFailure::WrongHandshakeType
        | ProtocolFailure::InvalidHandshakeExtensionLength
        | ProtocolFailure::UnexpectedPhaseOnePacket
        | ProtocolFailure::WrongSequence
        | ProtocolFailure::UnknownActivePacket => FailureDisposition::SilentReset,
    }
}

/// Controlled version-field mutations which the pinned server accepted far
/// enough to return a server handshake. This is an evidence label, not a claim
/// that every intermediate version is supported.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ObservedHandshakeVersionVariant {
    Target5161687,
    Version515,
    Build1686,
    Minimum275,
    Unobserved,
}

pub const fn observed_handshake_version_variant(
    version: u32,
    build: u32,
    minimum_version: u32,
) -> ObservedHandshakeVersionVariant {
    match (version, build, minimum_version) {
        (516, 1687, 276) => ObservedHandshakeVersionVariant::Target5161687,
        (515, 1687, 276) => ObservedHandshakeVersionVariant::Version515,
        (516, 1686, 276) => ObservedHandshakeVersionVariant::Build1686,
        (516, 1687, 275) => ObservedHandshakeVersionVariant::Minimum275,
        _ => ObservedHandshakeVersionVariant::Unobserved,
    }
}

/// What is known about an idle initialized 516.1687 session.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ObservedIdleBehavior {
    /// Longest controlled observation during which the connection remained open.
    pub open_lower_bound_ms: u64,
    /// Whether any application-level keepalive packet was observed in that window.
    pub application_keepalive_observed: bool,
}

pub const OBSERVED_IDLE_BEHAVIOR_516_1687: ObservedIdleBehavior = ObservedIdleBehavior {
    open_lower_bound_ms: 300_000,
    application_keepalive_observed: false,
};

/// Exact strength of the retained idle evidence. No close was observed, so an
/// official timeout value cannot be inferred from the lower bound.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IdleTimeoutEvidence {
    UnknownAboveObservedLowerBound { open_lower_bound_ms: u64 },
}

pub const IDLE_TIMEOUT_EVIDENCE_516_1687: IdleTimeoutEvidence =
    IdleTimeoutEvidence::UnknownAboveObservedLowerBound {
        open_lower_bound_ms: OBSERVED_IDLE_BEHAVIOR_516_1687.open_lower_bound_ms,
    };

/// Layer to which an operator-selected inactivity deadline belongs.
///
/// This does not claim DreamDaemon can never close an inactive socket. No
/// deadline was recovered from the wire receiver, and no keepalive packet
/// exists in the target selector inventory; a host may impose its own policy.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IdleDeadlineLayer {
    HostOperationalPolicy,
}

pub const IDLE_DEADLINE_LAYER_516_1687: IdleDeadlineLayer =
    IdleDeadlineLayer::HostOperationalPolicy;

/// Protocol-layer default: do not invent an idle deadline from a lower-bound
/// observation. Deployments may apply a separate transport policy.
pub const fn application_idle_deadline_ms_516_1687() -> Option<u64> {
    None
}

/// Reconnection behavior proven by repeated fresh connections after clean and
/// malformed sessions. No resumable-session token has been identified.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReconnectSemantics {
    FreshHandshake,
}

pub const RECONNECT_SEMANTICS_516_1687: ReconnectSemantics = ReconnectSemantics::FreshHandshake;

/// Connection endings after which a fresh handshake was observed to succeed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PriorConnectionEnding {
    CleanQuit,
    SilentReset,
    AbandonedPartialHeader,
    AbandonedPartialPayload,
}

pub const fn reconnect_after_516_1687(_ending: PriorConnectionEnding) -> ReconnectSemantics {
    // Every controlled variant established only a new independent session.
    ReconnectSemantics::FreshHandshake
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn official_failure_matrix_preserves_distinct_close_behaviors() {
        assert_eq!(
            official_516_1687_failure_disposition(ProtocolFailure::InvalidPhaseOnePayload),
            FailureDisposition::Disconnect(ServerDisconnectCode::InvalidInitialization)
        );
        assert_eq!(
            official_516_1687_failure_disposition(ProtocolFailure::WrongSequence),
            FailureDisposition::SilentReset
        );
        assert_eq!(
            official_516_1687_failure_disposition(ProtocolFailure::EarlyCommandOrTopic),
            FailureDisposition::DropAndContinue
        );
        assert_eq!(
            official_516_1687_failure_disposition(ProtocolFailure::InvalidHandshakeExtensionLength),
            FailureDisposition::SilentReset
        );
    }

    #[test]
    fn accepted_version_mutations_are_evidence_scoped() {
        assert_eq!(
            observed_handshake_version_variant(516, 1687, 276),
            ObservedHandshakeVersionVariant::Target5161687
        );
        assert_eq!(
            observed_handshake_version_variant(515, 1687, 276),
            ObservedHandshakeVersionVariant::Version515
        );
        assert_eq!(
            observed_handshake_version_variant(516, 1686, 276),
            ObservedHandshakeVersionVariant::Build1686
        );
        assert_eq!(
            observed_handshake_version_variant(516, 1687, 275),
            ObservedHandshakeVersionVariant::Minimum275
        );
        assert_eq!(
            observed_handshake_version_variant(514, 1600, 200),
            ObservedHandshakeVersionVariant::Unobserved
        );
    }

    #[test]
    fn idle_fact_is_a_lower_bound_not_an_invented_timeout() {
        let observed = OBSERVED_IDLE_BEHAVIOR_516_1687;
        assert_eq!(observed.open_lower_bound_ms, 300_000);
        assert!(!observed.application_keepalive_observed);
        assert_eq!(
            IDLE_TIMEOUT_EVIDENCE_516_1687,
            IdleTimeoutEvidence::UnknownAboveObservedLowerBound {
                open_lower_bound_ms: 300_000
            }
        );
        assert_eq!(application_idle_deadline_ms_516_1687(), None);
        assert_eq!(
            IDLE_DEADLINE_LAYER_516_1687,
            IdleDeadlineLayer::HostOperationalPolicy
        );
    }

    #[test]
    fn partial_connections_do_not_create_resume_state() {
        for ending in [
            PriorConnectionEnding::CleanQuit,
            PriorConnectionEnding::SilentReset,
            PriorConnectionEnding::AbandonedPartialHeader,
            PriorConnectionEnding::AbandonedPartialPayload,
        ] {
            assert_eq!(
                reconnect_after_516_1687(ending),
                ReconnectSemantics::FreshHandshake
            );
        }
    }
}
