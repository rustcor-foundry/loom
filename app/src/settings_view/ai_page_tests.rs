use super::{
    derive_agent_attribution_toggle_state, format_catalog_number, hermes_agent_setup_command,
    hermes_agent_verify_command, is_local_ai_picker_model_id, model_catalog_load_notice,
    model_catalog_model_metadata, powershell_single_quoted, AgentAttributionToggleState,
    ModelCatalogLoadState,
};
use crate::{
    ai::models_dev::{ModelsDevCost, ModelsDevLimit, ModelsDevModalities, ModelsDevModel},
    workspaces::workspace::AdminEnablementSetting,
};

#[test]
fn respect_user_setting_returns_user_pref_unlocked() {
    let state = derive_agent_attribution_toggle_state(
        &AdminEnablementSetting::RespectUserSetting,
        true,
        true,
    );
    assert_eq!(
        state,
        AgentAttributionToggleState {
            is_enabled: true,
            is_forced_by_org: false,
            is_disabled: false,
        }
    );
}

#[test]
fn respect_user_setting_with_user_off_returns_unchecked_unlocked() {
    let state = derive_agent_attribution_toggle_state(
        &AdminEnablementSetting::RespectUserSetting,
        false,
        true,
    );
    assert_eq!(
        state,
        AgentAttributionToggleState {
            is_enabled: false,
            is_forced_by_org: false,
            is_disabled: false,
        }
    );
}

#[test]
fn team_enable_locks_toggle_on_regardless_of_user_pref() {
    let state = derive_agent_attribution_toggle_state(&AdminEnablementSetting::Enable, false, true);
    assert_eq!(
        state,
        AgentAttributionToggleState {
            is_enabled: true,
            is_forced_by_org: true,
            is_disabled: true,
        }
    );
}

#[test]
fn team_disable_locks_toggle_off_regardless_of_user_pref() {
    let state = derive_agent_attribution_toggle_state(&AdminEnablementSetting::Disable, true, true);
    assert_eq!(
        state,
        AgentAttributionToggleState {
            is_enabled: false,
            is_forced_by_org: true,
            is_disabled: true,
        }
    );
}

#[test]
fn ai_globally_disabled_marks_toggle_disabled_but_not_forced() {
    let state = derive_agent_attribution_toggle_state(
        &AdminEnablementSetting::RespectUserSetting,
        true,
        false,
    );
    assert_eq!(
        state,
        AgentAttributionToggleState {
            is_enabled: true,
            is_forced_by_org: false,
            is_disabled: true,
        }
    );
}

#[test]
fn team_force_takes_precedence_over_global_ai_disabled() {
    let state =
        derive_agent_attribution_toggle_state(&AdminEnablementSetting::Enable, false, false);
    assert_eq!(
        state,
        AgentAttributionToggleState {
            is_enabled: true,
            is_forced_by_org: true,
            is_disabled: true,
        }
    );
}

#[test]
fn model_catalog_metadata_labels_consumed_capabilities() {
    let model = ModelsDevModel {
        id: "gpt-5-mini".to_string(),
        name: "GPT-5 mini".to_string(),
        family: Some("gpt-5".to_string()),
        reasoning: Some(true),
        tool_call: Some(true),
        open_weights: Some(true),
        cost: Some(ModelsDevCost {
            input: Some(0.25),
            output: Some(2.0),
        }),
        limit: Some(ModelsDevLimit {
            context: Some(400_000),
            output: Some(128_000),
        }),
        modalities: Some(ModelsDevModalities {
            input: vec!["text".to_string(), "image".to_string()],
        }),
    };

    assert_eq!(
        model_catalog_model_metadata(&model),
        vec![
            "tools",
            "reasoning",
            "open weights",
            "400K context",
            "128K output",
            "$0.25/$2.00 per 1M",
            "image input",
        ]
    );
}

#[test]
fn model_catalog_load_notice_keeps_cached_catalog_visible() {
    assert_eq!(
        model_catalog_load_notice(&ModelCatalogLoadState::Loading, true),
        Some((
            "Refreshing model catalog",
            "Keeping cached provider metadata visible while the refresh runs.".to_string()
        ))
    );

    let failed = model_catalog_load_notice(
        &ModelCatalogLoadState::Failed("Could not refresh models.dev catalog.".to_string()),
        true,
    )
    .expect("cached failure should show a notice");
    assert_eq!(failed.0, "Using cached model catalog");
    assert!(failed
        .1
        .contains("Showing the last cached provider metadata."));

    assert_eq!(
        model_catalog_load_notice(
            &ModelCatalogLoadState::Failed("No catalog".to_string()),
            false
        ),
        None
    );
}

#[test]
fn catalog_number_formatter_uses_short_stable_units() {
    assert_eq!(format_catalog_number(999), "999");
    assert_eq!(format_catalog_number(128_000), "128K");
    assert_eq!(format_catalog_number(1_000_000), "1M");
}

#[test]
fn hermes_agent_setup_command_enables_loopback_api_server() {
    let command = hermes_agent_setup_command("secret'key");

    assert!(command.contains("$env:API_SERVER_ENABLED = 'true'"));
    assert!(command.contains("$env:API_SERVER_HOST = '127.0.0.1'"));
    assert!(command.contains("$env:API_SERVER_PORT = '8642'"));
    assert!(command.contains("$env:API_SERVER_KEY = 'secret''key'"));
    assert!(command.ends_with("hermes gateway"));
}

#[test]
fn hermes_agent_verify_command_checks_models_and_chat_completion() {
    let command = hermes_agent_verify_command("localhost:8642", "sk-hermes");

    assert!(command.contains("$headers.Authorization = 'Bearer ' + 'sk-hermes'"));
    assert!(command.contains("http://localhost:8642/v1/models"));
    assert!(command.contains("http://localhost:8642/v1/chat/completions"));
    assert!(command.contains("hermes-ok"));
}

#[test]
fn powershell_single_quoted_escapes_embedded_quotes() {
    assert_eq!(powershell_single_quoted("a'b"), "'a''b'");
}

#[test]
fn local_ai_picker_model_id_excludes_byok_ollama_cloud_entries() {
    assert!(is_local_ai_picker_model_id("ollama:qwen2.5-coder:7b"));
    assert!(is_local_ai_picker_model_id("local:custom-model"));
    assert!(is_local_ai_picker_model_id("llama.cpp:tinyllama"));
    assert!(is_local_ai_picker_model_id("hermes-agent:default"));

    assert!(!is_local_ai_picker_model_id(
        "byop:api_key:ollama:gpt-oss:120b"
    ));
    assert!(!is_local_ai_picker_model_id(
        "byop:api_key:openrouter:gpt-5"
    ));
}
