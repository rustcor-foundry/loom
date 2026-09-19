use super::ChannelConfig;
use crate::AppId;

#[test]
fn loom_channel_config_disables_hosted_services() {
    let config =
        ChannelConfig::disabled_for_loom(AppId::new("net", "rustcor", "LoomTest"), "loom-test.log");

    assert_eq!(config.server_config.server_root_url, "http://127.0.0.1:9");
    assert_eq!(
        config.server_config.rtc_server_url,
        "ws://127.0.0.1:9/graphql/v2"
    );
    assert!(config.server_config.session_sharing_server_url.is_none());
    assert!(config.server_config.firebase_auth_api_key.is_empty());
    assert_eq!(config.oz_config.oz_root_url, "http://127.0.0.1:9");
    assert!(config.telemetry_config.is_none());
    assert!(config.autoupdate_config.is_none());
    assert!(config.crash_reporting_config.is_none());
    assert!(config.mcp_static_config.is_none());
}
