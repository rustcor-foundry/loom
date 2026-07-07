# Account-Free AI

Loom's AI features work without a hosted account. You have three paths:

| Path | What you need | Best for |
|------|--------------|----------|
| **Local AI** | Ollama, llama.cpp, Hermes Agent, or any OpenAI-compatible server running locally | Privacy-first, no internet, no cost |
| **BYO API Key** | API key from Anthropic, OpenAI, etc. | Pay-as-you-go access to cloud models |
| **CLI Backend** | Claude, Codex, or Gemini CLI installed and authenticated | Use your existing provider subscription or local CLI workflow |

Browser-based hosted account signup and sign-in are currently disabled in Loom builds while local user and credential-vault support are designed. Local AI, BYOK providers, and CLI backends remain the supported paths.

Loom also supports an optional local app lock for single-user setups. If you
want the app to require a local passphrase before opening, enable it from
Settings -> Privacy. It is disabled by default and does not require a hosted
account.

## Onboarding

When you first launch Loom, onboarding is local-first:

- It lets you complete setup without visiting a hosted signup page.
- It asks for basic workspace intent, feature-surface choices, helper defaults, and theme.
- It drops you into the app with AI surfaces enabled for local, BYOK, and CLI-backed use.
- Hosted account sign-in surfaces stay disabled until Loom has a local-first user framework.
- An optional local passphrase lock can be enabled later from Privacy settings if you want device-level gating without hosted login.

The account-free path lands you in the app with AI functionality as long as you've configured one of the three options above.

## Bringing Your Own API Key

1. Open **Settings -> AI -> API Keys**.
2. Enable API-key setup with the local **Enable API keys** toggle.
3. Enter your key for whichever provider you use:
   - **Anthropic** - get a key at [console.anthropic.com](https://console.anthropic.com)
   - **OpenAI** - get a key at [platform.openai.com](https://platform.openai.com)
   - **Ollama** - use an Ollama Cloud/Pro API key for `https://ollama.com/api`; stock local Ollama still works through Local AI without a key.
   - Other supported BYOK providers appear in the same settings area as provider templates are added.
4. Use **Refresh models** in the API Keys section if you want to poll provider model-list endpoints immediately. Loom also polls after supported key changes, saves non-secret provider templates locally, and refreshes the model pickers. Ollama keys poll Ollama Cloud through `/api/tags`; stock Ollama can be discovered from its local `/models` endpoint without an API key as long as Ollama is running.
5. Check **Available BYOK models** in the same section. It shows discovered entries and whether each one is ready, missing a key, or blocked by API-key setup.
6. The key is stored locally and never sent anywhere except the provider's own API endpoint.

API key entry is available to both signed-in and account-free users. It does not require a paid hosted plan.

## What Requires A Hosted Account

- Loom-hosted managed cloud AI when selected or used through explicit cloud escalation.
- Account-backed Loom cloud services when they are enabled.
- Current hosted session sharing and remote-control flows.

Loom Drive is currently a placeholder for local shares and future optional Loom
cloud services. It does not send account-free users to a hosted signup page.

Referrals and hosted signup CTAs have been removed from Settings. The Account page now shows a local-account placeholder while local credentials and stronger local identity support are planned.

Everything else - local AI, CLI backends, BYO API keys, all terminal and editor features - works without an account.

## Privacy

When using local AI or a CLI backend, your prompts never leave your machine unless the CLI itself sends them to its provider. When using a BYO API key, prompts go directly to the provider under your own account. Loom-hosted servers are not involved.
