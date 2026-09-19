use super::*;
use crate::test_util::terminal::initialize_app_for_terminal_view;
use warpui::App;

#[test]
fn llm_info_deserializes_without_base_model_name() {
    let raw = r#"{
            "display_name": "gpt-4o",
            "id": "gpt-4o",
            "usage_metadata": {
                "request_multiplier": 1,
                "credit_multiplier": null
            },
            "description": null,
            "disable_reason": null,
            "vision_supported": false,
            "spec": null,
            "provider": "Unknown"
        }"#;

    let info: LLMInfo = serde_json::from_str(raw).expect("should deserialize");
    assert_eq!(info.display_name, "gpt-4o");
    assert_eq!(info.base_model_name, "gpt-4o");
}

#[test]
fn llm_info_deserializes_host_configs_as_vec() {
    // Wire format from server: host_configs is a Vec
    let raw = r#"{
            "display_name": "gpt-4o",
            "id": "gpt-4o",
            "usage_metadata": { "request_multiplier": 1, "credit_multiplier": null },
            "provider": "OpenAI",
            "host_configs": [
                { "enabled": true, "model_routing_host": "DirectApi" },
                { "enabled": false, "model_routing_host": "AwsBedrock" }
            ]
        }"#;

    let info: LLMInfo = serde_json::from_str(raw).expect("should deserialize vec format");
    assert_eq!(info.display_name, "gpt-4o");
    assert_eq!(info.host_configs.len(), 2);
    assert!(
        info.host_configs
            .get(&LLMModelHost::DirectApi)
            .unwrap()
            .enabled
    );
    assert!(
        !info
            .host_configs
            .get(&LLMModelHost::AwsBedrock)
            .unwrap()
            .enabled
    );
}

#[test]
fn llm_info_round_trip_serializes_and_deserializes() {
    // Start with wire format (Vec)
    let wire_json = r#"{
            "display_name": "claude-3",
            "base_model_name": "claude-3",
            "id": "claude-3",
            "usage_metadata": { "request_multiplier": 2, "credit_multiplier": 1.5 },
            "description": "A powerful model",
            "vision_supported": true,
            "provider": "Anthropic",
            "host_configs": [
                { "enabled": true, "model_routing_host": "DirectApi" }
            ]
        }"#;

    // Deserialize from wire format
    let info: LLMInfo = serde_json::from_str(wire_json).expect("should deserialize");

    // Serialize (produces HashMap format)
    let serialized = serde_json::to_string(&info).expect("should serialize");

    // Deserialize again (from HashMap format)
    let round_tripped: LLMInfo =
        serde_json::from_str(&serialized).expect("should deserialize after round trip");

    assert_eq!(info, round_tripped);
}

#[test]
fn local_models_are_available_to_base_and_full_terminal_use_pools() {
    let local = llm_info_for_test("local:qwen2.5-coder:7b", LLMProvider::Local);
    let mut preferences = LLMPreferences {
        models_by_feature: ModelsByFeature::default(),
        local_models: vec![local.clone()],
        cli_subscription_models: Vec::new(),
        provider_template_models: Vec::new(),
        local_backend_statuses: Vec::new(),
        last_update: None,
        base_llm_for_terminal_view: HashMap::new(),
    };

    preferences.apply_local_models_to_model_pools();

    assert!(preferences
        .get_base_llm_choices_for_agent_mode()
        .any(|llm| llm.id == local.id));
    assert!(preferences
        .get_cli_agent_llm_choices()
        .any(|llm| llm.id == local.id));
}

#[test]
fn clearing_local_models_removes_them_from_full_terminal_use_pool() {
    let local = llm_info_for_test("local:qwen2.5-coder:7b", LLMProvider::Local);
    let mut preferences = LLMPreferences {
        models_by_feature: ModelsByFeature::default(),
        local_models: vec![local.clone()],
        cli_subscription_models: Vec::new(),
        provider_template_models: Vec::new(),
        local_backend_statuses: Vec::new(),
        last_update: None,
        base_llm_for_terminal_view: HashMap::new(),
    };

    preferences.apply_local_models_to_model_pools();
    preferences.local_models.clear();
    preferences.apply_local_models_to_model_pools();

    assert!(!preferences
        .get_cli_agent_llm_choices()
        .any(|llm| llm.id == local.id));
}

#[test]
fn provider_template_models_are_available_to_base_and_full_terminal_use_pools() {
    let template = provider_template_for_test("openai", "GPT-5 mini");
    let byop = provider_template_llm_info(&template);
    let mut preferences = LLMPreferences {
        models_by_feature: ModelsByFeature::default(),
        local_models: Vec::new(),
        cli_subscription_models: Vec::new(),
        provider_template_models: vec![byop.clone()],
        local_backend_statuses: Vec::new(),
        last_update: None,
        base_llm_for_terminal_view: HashMap::new(),
    };

    preferences.apply_provider_template_models_to_model_pools();

    assert!(preferences
        .get_base_llm_choices_for_agent_mode()
        .any(|llm| llm.id == byop.id));
    assert!(preferences
        .get_cli_agent_llm_choices()
        .any(|llm| llm.id == byop.id));
}

#[test]
fn local_model_refresh_preserves_ollama_provider_template_choices() {
    let mut template = provider_template_for_test("ollama", "GPT OSS Cloud");
    template.protocol = Some(crate::ai::provider_protocols::ProviderProtocol::OllamaNative);
    template.endpoint = Some("https://ollama.com/api".to_string());
    let byok = provider_template_llm_info(&template);
    let discovered_local = llm_info_for_test("ollama:qwen2.5-coder:7b", LLMProvider::Local);
    let mut preferences = LLMPreferences {
        models_by_feature: ModelsByFeature::default(),
        local_models: vec![discovered_local.clone()],
        cli_subscription_models: Vec::new(),
        provider_template_models: vec![byok.clone()],
        local_backend_statuses: Vec::new(),
        last_update: None,
        base_llm_for_terminal_view: HashMap::new(),
    };

    preferences.apply_provider_template_models_to_model_pools();
    preferences.apply_local_models_to_model_pools();

    assert!(preferences
        .get_cli_agent_llm_choices()
        .any(|llm| llm.id == byok.id));
    assert!(preferences
        .get_cli_agent_llm_choices()
        .any(|llm| llm.id == discovered_local.id));
}

#[test]
fn clearing_provider_template_models_removes_previous_byop_choices() {
    let template = provider_template_for_test("openai", "GPT-5 mini");
    let byop = provider_template_llm_info(&template);
    let mut preferences = LLMPreferences {
        models_by_feature: ModelsByFeature::default(),
        local_models: Vec::new(),
        cli_subscription_models: Vec::new(),
        provider_template_models: vec![byop.clone()],
        local_backend_statuses: Vec::new(),
        last_update: None,
        base_llm_for_terminal_view: HashMap::new(),
    };

    preferences.apply_provider_template_models_to_model_pools();
    preferences.provider_template_models.clear();
    preferences.apply_provider_template_models_to_model_pools();

    assert!(!preferences
        .get_cli_agent_llm_choices()
        .any(|llm| llm.id == byop.id));
}

#[test]
fn cli_subscription_models_are_available_to_base_coding_and_full_terminal_use_pools() {
    let codex = llm_info_for_test("codex", LLMProvider::OpenAI);
    let mut preferences = LLMPreferences {
        models_by_feature: ModelsByFeature::default(),
        local_models: Vec::new(),
        cli_subscription_models: vec![codex.clone()],
        provider_template_models: Vec::new(),
        local_backend_statuses: Vec::new(),
        last_update: None,
        base_llm_for_terminal_view: HashMap::new(),
    };

    preferences.apply_cli_subscription_models_to_model_pools();

    assert!(preferences
        .get_base_llm_choices_for_agent_mode()
        .any(|llm| llm.id == codex.id));
    assert!(preferences
        .models_by_feature
        .coding
        .choices
        .iter()
        .any(|llm| llm.id == codex.id));
    assert!(preferences
        .get_cli_agent_llm_choices()
        .any(|llm| llm.id == codex.id));
}

#[test]
fn local_ai_settings_events_refresh_local_model_choices() {
    use settings::ChangeEventReason;

    assert!(is_local_ai_settings_event(
        &AISettingsChangedEvent::LocalAIOllamaEndpoint {
            change_event_reason: ChangeEventReason::LocalChange,
        },
    ));
    assert!(is_local_ai_settings_event(
        &AISettingsChangedEvent::LocalAIHermesAgentApiKey {
            change_event_reason: ChangeEventReason::LocalChange,
        },
    ));
    assert!(!is_local_ai_settings_event(
        &AISettingsChangedEvent::ApiKeysEnabled {
            change_event_reason: ChangeEventReason::LocalChange,
        },
    ));
}

#[test]
fn provider_template_model_id_round_trips_template_id() {
    let template = provider_template_for_test("anthropic", "Claude Sonnet");
    let model_id = provider_template_model_id(&template);

    assert_eq!(
        provider_template_id_from_model_id(&model_id),
        Some(template.id)
    );
}

#[test]
fn provider_template_models_skip_local_and_protocol_less_templates() {
    let mut local = provider_template_for_test("ollama", "Qwen Coder");
    local.kind = ProviderTemplateKind::LocalOpenAICompatible;
    let mut missing_protocol = provider_template_for_test("openai", "GPT-5 mini");
    missing_protocol.protocol = None;

    assert!(provider_template_models_from_templates(&[local, missing_protocol]).is_empty());
}

#[test]
fn provider_template_models_are_capped_per_provider() {
    let templates = (0..MAX_PROVIDER_TEMPLATE_MODELS_PER_PROVIDER + 5)
        .map(|index| provider_template_for_test("openrouter", &format!("Model {index}")))
        .collect::<Vec<_>>();

    let models = provider_template_models_from_templates(&templates);

    assert_eq!(models.len(), MAX_PROVIDER_TEMPLATE_MODELS_PER_PROVIDER);
}

#[test]
fn provider_template_models_disable_when_api_key_setup_is_missing() {
    let template = provider_template_for_test("openai", "GPT-5 mini");
    let readiness = ProviderTemplateModelReadiness {
        api_keys_enabled: true,
        api_keys: ai::api_keys::ApiKeys::default(),
    };

    let model = provider_template_llm_info_with_readiness(&template, Some(&readiness));

    assert_eq!(
        model.disable_reason,
        Some(DisableReason::ByokSetupIncomplete)
    );
    assert!(model
        .description
        .as_deref()
        .is_some_and(|description| description.contains("API key missing")));
    assert_eq!(
        model_disable_status_label_for_model(&model, &DisableReason::ByokSetupIncomplete),
        "key missing"
    );
}

#[test]
fn disabled_model_status_labels_distinguish_hosted_and_setup_states() {
    assert_eq!(
        model_disable_status_label(&DisableReason::RequiresUpgrade),
        "hosted plan"
    );
    assert_eq!(
        model_disable_status_label(&DisableReason::OutOfRequests),
        "hosted plan"
    );
    assert_eq!(
        model_disable_status_label(&DisableReason::ByokSetupIncomplete),
        "setup needed"
    );
    assert_eq!(
        model_disable_status_label(&DisableReason::ProviderOutage),
        "provider outage"
    );
}

#[test]
fn provider_template_models_disable_when_endpoint_setup_is_missing() {
    let mut template = provider_template_for_test("custom-provider", "Custom Model");
    template.protocol = Some(crate::ai::provider_protocols::ProviderProtocol::OpenAICompatible);
    let readiness = ProviderTemplateModelReadiness {
        api_keys_enabled: true,
        api_keys: ai::api_keys::ApiKeys {
            openai: Some("sk-openai".to_string()),
            ..Default::default()
        },
    };

    let model = provider_template_llm_info_with_readiness(&template, Some(&readiness));

    assert_eq!(
        model.disable_reason,
        Some(DisableReason::ByokSetupIncomplete)
    );
    assert!(model
        .description
        .as_deref()
        .is_some_and(|description| description.contains("endpoint missing")));
    assert_eq!(
        model_disable_status_label_for_model(&model, &DisableReason::ByokSetupIncomplete),
        "endpoint missing"
    );
}

#[test]
fn provider_template_models_are_enabled_when_key_and_endpoint_are_ready() {
    let template = provider_template_for_test("openai", "GPT-5 mini");
    let readiness = ProviderTemplateModelReadiness {
        api_keys_enabled: true,
        api_keys: ai::api_keys::ApiKeys {
            openai: Some("sk-openai".to_string()),
            ..Default::default()
        },
    };

    let model = provider_template_llm_info_with_readiness(&template, Some(&readiness));

    assert_eq!(model.disable_reason, None);
    assert_eq!(
        model.description.as_deref(),
        Some("BYOK via OpenAI Responses")
    );
}

#[test]
fn provider_template_models_are_enabled_for_ollama_api_key_provider() {
    let mut template = provider_template_for_test("ollama", "Qwen Coder");
    template.protocol =
        Some(crate::ai::provider_protocols::ProviderProtocol::OllamaOpenAICompatible);
    let readiness = ProviderTemplateModelReadiness {
        api_keys_enabled: true,
        api_keys: ai::api_keys::ApiKeys {
            ollama: Some("ollama-key".to_string()),
            ..Default::default()
        },
    };

    let model = provider_template_llm_info_with_readiness(&template, Some(&readiness));

    assert_eq!(model.disable_reason, None);
    assert_eq!(model.provider, LLMProvider::Local);
    assert_eq!(
        model.description.as_deref(),
        Some("BYOK via Ollama OpenAI-compatible")
    );
}

#[test]
fn provider_template_models_are_enabled_for_ollama_without_api_key() {
    let mut template = provider_template_for_test("ollama", "Qwen Coder");
    template.protocol =
        Some(crate::ai::provider_protocols::ProviderProtocol::OllamaOpenAICompatible);
    let readiness = ProviderTemplateModelReadiness {
        api_keys_enabled: true,
        api_keys: ai::api_keys::ApiKeys::default(),
    };

    let model = provider_template_llm_info_with_readiness(&template, Some(&readiness));

    assert_eq!(model.disable_reason, None);
    assert_eq!(model.provider, LLMProvider::Local);
}

#[test]
fn provider_template_models_disable_ollama_cloud_when_api_key_missing() {
    let mut template = provider_template_for_test("ollama", "GPT OSS Cloud");
    template.protocol = Some(crate::ai::provider_protocols::ProviderProtocol::OllamaNative);
    template.endpoint = Some("https://ollama.com/api".to_string());
    let readiness = ProviderTemplateModelReadiness {
        api_keys_enabled: true,
        api_keys: ai::api_keys::ApiKeys::default(),
    };

    let model = provider_template_llm_info_with_readiness(&template, Some(&readiness));

    assert_eq!(
        model.disable_reason,
        Some(DisableReason::ByokSetupIncomplete)
    );
    assert!(model
        .description
        .as_deref()
        .is_some_and(|description| description.contains("API key missing")));
}

#[test]
fn provider_template_models_are_enabled_for_ollama_cloud_with_api_key() {
    let mut template = provider_template_for_test("ollama", "GPT OSS Cloud");
    template.protocol = Some(crate::ai::provider_protocols::ProviderProtocol::OllamaNative);
    template.endpoint = Some("https://ollama.com/api".to_string());
    let readiness = ProviderTemplateModelReadiness {
        api_keys_enabled: true,
        api_keys: ai::api_keys::ApiKeys {
            ollama: Some("ollama-key".to_string()),
            ..Default::default()
        },
    };

    let model = provider_template_llm_info_with_readiness(&template, Some(&readiness));

    assert_eq!(model.disable_reason, None);
    assert_eq!(model.provider, LLMProvider::Local);
    assert_eq!(model.description.as_deref(), Some("BYOK via Ollama Cloud"));
}

#[test]
fn provider_template_models_label_nvidia_as_a_named_provider() {
    let template = provider_template_for_test("nvidia", "Nemotron");

    let model = provider_template_llm_info(&template);

    assert_eq!(model.provider, LLMProvider::Nvidia);
}

#[test]
fn provider_template_models_are_enabled_for_manual_openai_compatible_provider() {
    let mut template = provider_template_for_test("custom-provider", "Custom Model");
    template.protocol = Some(crate::ai::provider_protocols::ProviderProtocol::OpenAICompatible);
    template.endpoint = Some("https://custom.example.com/v1".to_string());
    let readiness = ProviderTemplateModelReadiness {
        api_keys_enabled: true,
        api_keys: ai::api_keys::ApiKeys {
            custom: HashMap::from([("custom-provider".to_string(), "custom-key".to_string())]),
            ..Default::default()
        },
    };

    let model = provider_template_llm_info_with_readiness(&template, Some(&readiness));

    assert_eq!(model.disable_reason, None);
    assert_eq!(
        model.description.as_deref(),
        Some("BYOK via OpenAI-compatible")
    );
}

fn llm_info_for_test(id: &str, provider: LLMProvider) -> LLMInfo {
    LLMInfo {
        display_name: id.to_string(),
        base_model_name: id.to_string(),
        id: id.into(),
        reasoning_level: None,
        usage_metadata: LLMUsageMetadata {
            request_multiplier: 1,
            credit_multiplier: None,
        },
        description: None,
        disable_reason: None,
        vision_supported: false,
        spec: None,
        provider,
        host_configs: HashMap::new(),
        discount_percentage: None,
    }
}

#[test]
fn deserialized_available_llms_with_missing_default_falls_back_to_first_choice() {
    let original = AvailableLLMs {
        default_id: "missing-default".into(),
        choices: vec![
            llm_info_for_test("local-ready", LLMProvider::Local),
            llm_info_for_test("hosted-ready", LLMProvider::OpenAI),
        ],
        preferred_codex_model_id: None,
    };
    let json = serde_json::to_string(&original).expect("available models should serialize");
    let deserialized: AvailableLLMs =
        serde_json::from_str(&json).expect("available models should deserialize");

    assert_eq!(deserialized.default_id.as_str(), "missing-default");
    assert_eq!(deserialized.default_llm_info().id.as_str(), "local-ready");
}

fn with_disable_reason(mut info: LLMInfo, reason: DisableReason) -> LLMInfo {
    info.disable_reason = Some(reason);
    info
}

#[test]
fn active_model_falls_back_to_first_ready_local_choice_when_default_is_disabled() {
    App::test((), |mut app| async move {
        initialize_app_for_terminal_view(&mut app);
        let disabled_default = with_disable_reason(
            llm_info_for_test("hosted-disabled", LLMProvider::OpenAI),
            DisableReason::Unavailable,
        );
        let ready_local = llm_info_for_test("local:qwen", LLMProvider::Local);

        app.update(|ctx| {
            LLMPreferences::handle(ctx).update(ctx, |preferences, _| {
                preferences.models_by_feature.agent_mode = AvailableLLMs {
                    default_id: disabled_default.id.clone(),
                    choices: vec![disabled_default, ready_local],
                    preferred_codex_model_id: None,
                };
            });

            let active = LLMPreferences::as_ref(ctx).get_active_base_model(ctx, None);
            assert_eq!(active.id.as_str(), "local:qwen");
        });
    })
}

#[test]
fn active_model_falls_back_when_profile_selection_becomes_disabled() {
    App::test((), |mut app| async move {
        initialize_app_for_terminal_view(&mut app);
        let ready_local = llm_info_for_test("local:ready", LLMProvider::Local);
        let disabled_byok = with_disable_reason(
            llm_info_for_test("byop:not-ready", LLMProvider::OpenAI),
            DisableReason::ByokSetupIncomplete,
        );

        app.update(|ctx| {
            LLMPreferences::handle(ctx).update(ctx, |preferences, _| {
                preferences.models_by_feature.agent_mode = AvailableLLMs {
                    default_id: ready_local.id.clone(),
                    choices: vec![ready_local, disabled_byok.clone()],
                    preferred_codex_model_id: None,
                };
            });
            let profile_id = *AIExecutionProfilesModel::as_ref(ctx)
                .active_profile(None, ctx)
                .id();
            AIExecutionProfilesModel::handle(ctx).update(ctx, |profiles, ctx| {
                profiles.set_base_model(profile_id, Some(disabled_byok.id), ctx);
            });

            let active = LLMPreferences::as_ref(ctx).get_active_base_model(ctx, None);
            assert_eq!(active.id.as_str(), "local:ready");
        });
    })
}

#[test]
fn model_fallback_keeps_ready_default_and_uses_raw_default_only_when_all_are_disabled() {
    App::test((), |mut app| async move {
        initialize_app_for_terminal_view(&mut app);

        app.update(|ctx| {
            let ready_default = llm_info_for_test("local:ready", LLMProvider::Local);
            let disabled_other = with_disable_reason(
                llm_info_for_test("byop:not-ready", LLMProvider::OpenAI),
                DisableReason::ByokSetupIncomplete,
            );
            let ready_choices = AvailableLLMs {
                default_id: ready_default.id.clone(),
                choices: vec![ready_default, disabled_other.clone()],
                preferred_codex_model_id: None,
            };
            let preferences = LLMPreferences::as_ref(ctx);
            assert_eq!(
                preferences
                    .fallback_llm_info(&ready_choices, ctx)
                    .id
                    .as_str(),
                "local:ready"
            );

            let all_disabled = AvailableLLMs {
                default_id: disabled_other.id.clone(),
                choices: vec![disabled_other],
                preferred_codex_model_id: None,
            };
            assert_eq!(
                preferences
                    .fallback_llm_info(&all_disabled, ctx)
                    .id
                    .as_str(),
                "byop:not-ready"
            );
        });
    })
}

fn provider_template_for_test(provider_id: &str, model_name: &str) -> ProviderTemplate {
    ProviderTemplate {
        id: format!("api_key:{provider_id}:{}", model_name.to_ascii_lowercase()),
        provider_id: provider_id.to_string(),
        provider_name: provider_id.to_string(),
        model_id: model_name.to_ascii_lowercase(),
        model_name: model_name.to_string(),
        kind: ProviderTemplateKind::ApiKey,
        endpoint: None,
        docs_url: None,
        protocol: Some(match provider_id {
            "anthropic" => crate::ai::provider_protocols::ProviderProtocol::AnthropicMessages,
            "nvidia" => crate::ai::provider_protocols::ProviderProtocol::OpenAICompatible,
            _ => crate::ai::provider_protocols::ProviderProtocol::OpenAIResponses,
        }),
        capabilities: crate::ai::provider_templates::ProviderTemplateCapabilities {
            tool_call: Some(true),
            reasoning: Some(true),
            context_limit: Some(128_000),
            output_limit: Some(16_000),
            image_input: Some(false),
        },
    }
}
