//! Phase 4: automatic frontier routing through the Conductor MCP probe.
//!
//! Loom queries Conductor’s `should_escalate` MCP tool before each
//! provider-selection round when the user has opted in via
//! `[conductor].follow_auto_escalate`. The verdict reorders the dispatcher
//! chain in [`crate::ai::agent::api::generate_multi_agent_output`] so a BYOK
//! frontier provider is tried before the local model.
//!
//! v1 ships only the off-by-default plumbing and decision shape. The actual
//! MCP call is wired in a follow-up slice; until then,
//! [`should_route_to_frontier`] returns
//! [`EscalationDecision::SkipUnconfigured`] when the feature is off, and
//! [`EscalationDecision::ProbeUnimplemented`] when the feature is on (so the
//! dispatcher falls through to the existing chain).

use std::time::Duration;

/// Loom-side configuration for Conductor routing. Lives in the user’s Loom
/// settings TOML under `[conductor]`. Default state is fully off.
///
/// `mcp_timeout` and `record_frontier_calls` are part of the v1 API contract
/// but are not yet read — they will be exercised by the MCP-wire slice that
/// issues the actual `should_escalate` call and the
/// `record_frontier_escalation` audit callback.
#[allow(dead_code)]
#[derive(Clone, Debug)]
pub struct ConductorRoutingConfig {
    /// When true, Loom queries Conductor’s `should_escalate` before each
    /// provider-selection round and reorders the dispatcher chain on a
    /// positive verdict. Off by default — the user must opt in at the Loom
    /// level even if Conductor’s own `auto_escalate` is set.
    pub follow_auto_escalate: bool,
    /// Hard timeout on the `should_escalate` MCP call. If Conductor is slow
    /// or the MCP server is in a bad state, Loom proceeds with the normal
    /// chain rather than blocking the agent turn.
    pub mcp_timeout: Duration,
    /// When true, Loom calls Conductor’s `record_frontier_escalation` after
    /// a BYOK round triggered by an escalation completes.
    pub record_frontier_calls: bool,
}

impl Default for ConductorRoutingConfig {
    fn default() -> Self {
        Self {
            follow_auto_escalate: false,
            mcp_timeout: Duration::from_millis(500),
            record_frontier_calls: true,
        }
    }
}

/// Outcome of the routing probe.
///
/// `Route` and `StayLocal` are the meaningful verdicts once the MCP call
/// is wired. `SkipUnconfigured` covers the common case where the feature
/// is off, no Conductor MCP server is active, or no repo path is
/// resolvable. `ProbeUnimplemented` is a transitional state for v1 — the
/// feature flag is on but the MCP call has not been wired yet, so the
/// dispatcher falls through to the existing chain.
///
/// `Route` and `StayLocal` are constructed by tests today; production
/// construction lands with the MCP-wire slice.
#[allow(dead_code)]
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EscalationDecision {
    /// Loom is not configured to honor Conductor’s policy, or Conductor is
    /// unreachable. Dispatcher proceeds with the normal chain.
    SkipUnconfigured { reason: String },
    /// Conductor’s policy says yes — try BYOK frontier first.
    Route {
        reason: String,
        frontier_model_hint: Option<String>,
    },
    /// Conductor’s policy says stay local.
    StayLocal { reason: String },
    /// Feature flag on but the MCP probe is not yet wired. Same downstream
    /// effect as `SkipUnconfigured` — caller should fall through to the
    /// existing chain.
    ProbeUnimplemented,
}

impl EscalationDecision {
    /// True when the dispatcher should reorder its chain to try BYOK first.
    /// Currently only used by tests; the dispatcher hook in
    /// `app/src/ai/agent/api/impl.rs` matches on the variant directly. Will
    /// become the production branch predicate when the MCP-wire slice lands.
    #[allow(dead_code)]
    pub fn should_route(&self) -> bool {
        matches!(self, Self::Route { .. })
    }
}

/// Decide whether the dispatcher should reorder its provider chain to put
/// BYOK frontier ahead of the local model.
///
/// The actual MCP call is intentionally not wired in v1. This function
/// answers two of the four cases — `SkipUnconfigured` and
/// `ProbeUnimplemented` — so the dispatcher hook and config plumbing can
/// land independently from the MCP wiring slice.
pub fn should_route_to_frontier(cfg: &ConductorRoutingConfig) -> EscalationDecision {
    if !cfg.follow_auto_escalate {
        return EscalationDecision::SkipUnconfigured {
            reason: "follow_auto_escalate is off in Loom settings".to_string(),
        };
    }
    // TODO(phase4-mcp-wire): issue tools/call should_escalate via the
    // existing TemplatableMCPServerManager. Until that lands, fall through
    // to the existing chain so behavior is unchanged on the opt-in path.
    EscalationDecision::ProbeUnimplemented
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_config_is_fully_off() {
        let cfg = ConductorRoutingConfig::default();
        assert!(!cfg.follow_auto_escalate);
        assert_eq!(cfg.mcp_timeout, Duration::from_millis(500));
        assert!(cfg.record_frontier_calls);
    }

    #[test]
    fn skips_when_follow_auto_escalate_is_off() {
        let cfg = ConductorRoutingConfig::default();
        let decision = should_route_to_frontier(&cfg);
        assert!(matches!(
            decision,
            EscalationDecision::SkipUnconfigured { .. }
        ));
        assert!(!decision.should_route());
    }

    #[test]
    fn probe_unimplemented_when_opted_in() {
        let cfg = ConductorRoutingConfig {
            follow_auto_escalate: true,
            ..Default::default()
        };
        let decision = should_route_to_frontier(&cfg);
        assert_eq!(decision, EscalationDecision::ProbeUnimplemented);
        // ProbeUnimplemented must NOT route; it falls through to the existing chain.
        assert!(!decision.should_route());
    }

    #[test]
    fn route_decision_routes() {
        let route = EscalationDecision::Route {
            reason: "on_risk threshold met".to_string(),
            frontier_model_hint: Some("claude-sonnet-4-6".to_string()),
        };
        assert!(route.should_route());
    }

    #[test]
    fn stay_local_decision_does_not_route() {
        let stay = EscalationDecision::StayLocal {
            reason: "verdict said no".to_string(),
        };
        assert!(!stay.should_route());
    }
}
