use std::collections::HashMap;

use crate::ai::mcp::templatable::{
    GalleryData, JsonTemplate, TemplatableMCPServer, TemplateVariable,
};
use crate::server::cloud_objects::update_manager::{UpdateManager, UpdateManagerEvent};
use crate::server::datetime_ext::DateTimeExt;
use chrono::DateTime;
use uuid::Uuid;
use warpui::{Entity, ModelContext, SingletonEntity};

const GITNEXUS_GALLERY_UUID: Uuid = Uuid::from_u128(0x51cf_66f8_fa21_4cf2_97dc_9bb6_f3f7_1a44);
const GITNEXUS_GALLERY_VERSION: i32 = 1;
#[cfg(feature = "private_orchestration")]
const CONDUCTOR_GALLERY_UUID: Uuid = Uuid::from_u128(0x8c43_e2b5_312f_4632_9ad3_4f98758f6c11);
#[cfg(feature = "private_orchestration")]
const CONDUCTOR_GALLERY_VERSION: i32 = 1;

fn builtin_gallery_items() -> Vec<GalleryMCPServer> {
    #[cfg_attr(not(feature = "private_orchestration"), allow(unused_mut))]
    let mut items = vec![gitnexus_gallery_item()];
    #[cfg(feature = "private_orchestration")]
    items.push(conductor_gallery_item());
    items
}

fn gitnexus_gallery_item() -> GalleryMCPServer {
    GalleryMCPServer::new(
        GITNEXUS_GALLERY_UUID,
        "GitNexus".to_string(),
        "Local repository knowledge graph for symbol context, impact analysis, change detection, and repo-aware search.".to_string(),
        GITNEXUS_GALLERY_VERSION,
        Some(
            r#"GitNexus runs as a local MCP server and serves repositories you have explicitly indexed.

Before installing, make sure Node.js 18 or newer is available on your PATH.

This installs only the MCP server command:

```json
{
  "GitNexus": {
    "command": "npx",
    "args": ["-y", "gitnexus@latest", "mcp"]
  }
}
```

Loom will not run `gitnexus setup` or index repositories automatically.

To index the current repository, run this yourself from the repo root:

```sh
npx gitnexus analyze
```

GitNexus stores its index in `.gitnexus/` inside the repository and tracks indexed repos in `~/.gitnexus/registry.json`. Treat that graph data as local project metadata."#
                .to_string(),
        ),
        JsonTemplate {
            json: r#"{
  "GitNexus": {
    "command": "npx",
    "args": ["-y", "gitnexus@latest", "mcp"]
  }
}"#
            .to_string(),
            variables: vec![],
        },
    )
}

#[cfg(feature = "private_orchestration")]
fn conductor_gallery_item() -> GalleryMCPServer {
    GalleryMCPServer::new(
        CONDUCTOR_GALLERY_UUID,
        "Conductor".to_string(),
        "Local multi-agent orchestration fabric for context packs, presence, claim leases, handoffs, journal evidence, and review gates.".to_string(),
        CONDUCTOR_GALLERY_VERSION,
        Some(
            r#"Conductor runs as a local MCP server and coordinates coding agents through presence, claims, handoffs, journal evidence, and review gates.

Before installing, make sure the `conductor` binary is available on your PATH. This installs only the MCP server command:

```json
{
  "Conductor": {
    "command": "conductor",
    "args": ["mcp", "serve"]
  }
}
```

Loom will not auto-enter a repository, create claims, write handoffs, request reviews, start optional providers, or modify the Conductor journal unless an agent calls a Conductor MCP tool through the normal Loom tool approval flow.

For the live multi-agent workflow, start the Conductor TUI in a terminal pane and enable this MCP server for agents that should read or update Conductor context."#
                .to_string(),
        ),
        JsonTemplate {
            json: r#"{
  "Conductor": {
    "command": "conductor",
    "args": ["mcp", "serve"]
  }
}"#
            .to_string(),
            variables: vec![],
        },
    )
}

fn templatable_from_gallery_item(gallery_item: GalleryMCPServer) -> Option<TemplatableMCPServer> {
    let uuid = gallery_item.uuid();
    let templatable = gallery_item.try_into();
    match templatable {
        Ok(templatable) => Some(templatable),
        Err(err) => {
            log::debug!("Failed to parse template for gallery item {uuid}: {err}");
            None
        }
    }
}

#[derive(Clone, Debug)]
pub struct GalleryMCPServer {
    uuid: Uuid,
    title: String,
    description: String,
    #[allow(dead_code)]
    version: i32,
    #[allow(dead_code)]
    instructions_in_markdown: Option<String>,
    json_template: JsonTemplate,
}

impl GalleryMCPServer {
    pub fn new(
        uuid: Uuid,
        title: String,
        description: String,
        version: i32,
        instructions_in_markdown: Option<String>,
        json_template: JsonTemplate,
    ) -> Self {
        Self {
            uuid,
            title,
            description,
            version,
            instructions_in_markdown,
            json_template,
        }
    }

    pub fn uuid(&self) -> Uuid {
        self.uuid
    }

    pub fn title(&self) -> String {
        self.title.clone()
    }

    pub fn description(&self) -> String {
        self.description.clone()
    }

    pub fn version(&self) -> i32 {
        self.version
    }

    pub fn json_template(&self) -> &JsonTemplate {
        &self.json_template
    }

    pub fn instructions_in_markdown(&self) -> Option<&String> {
        self.instructions_in_markdown.as_ref()
    }
}

impl TryFrom<GalleryMCPServer> for TemplatableMCPServer {
    type Error = String;

    fn try_from(gallery_server: GalleryMCPServer) -> Result<Self, Self::Error> {
        let GalleryMCPServer {
            uuid: gallery_uuid,
            title,
            description,
            version: gallery_version,
            instructions_in_markdown: _,
            json_template,
        } = gallery_server;

        Ok(TemplatableMCPServer {
            uuid: Uuid::new_v4(),
            name: title,
            description: Some(description),
            template: json_template,
            version: DateTime::now().timestamp(),
            gallery_data: Some(GalleryData {
                gallery_item_id: gallery_uuid,
                version: gallery_version,
            }),
        })
    }
}

pub struct MCPGalleryManager {
    gallery_items: HashMap<Uuid, GalleryMCPServer>,
    templatable_mcp_servers: HashMap<Uuid, TemplatableMCPServer>,
}

impl MCPGalleryManager {
    pub fn new(ctx: &mut ModelContext<Self>) -> Self {
        let mut gallery_manager = Self {
            gallery_items: Default::default(),
            templatable_mcp_servers: Default::default(),
        };
        gallery_manager.add_builtin_gallery_items();

        // Subscribe to UpdateManager events to receive MCP gallery updates
        let update_manager = UpdateManager::handle(ctx);
        ctx.subscribe_to_model(&update_manager, |me, event, ctx| {
            if let UpdateManagerEvent::MCPGalleryUpdated { templates } = event {
                me.update_gallery_items(templates.clone(), ctx);
            }
        });

        gallery_manager
    }

    fn add_builtin_gallery_items(&mut self) {
        for gallery_item in builtin_gallery_items() {
            let gallery_uuid = gallery_item.uuid();
            let Some(templatable_mcp_server) = templatable_from_gallery_item(gallery_item.clone())
            else {
                continue;
            };

            self.gallery_items.insert(gallery_uuid, gallery_item);
            self.templatable_mcp_servers
                .insert(gallery_uuid, templatable_mcp_server);
        }
    }

    pub fn get_gallery(&self) -> Vec<GalleryMCPServer> {
        self.gallery_items.values().cloned().collect()
    }

    pub fn get_gallery_item(&self, gallery_uuid: Uuid) -> Option<&GalleryMCPServer> {
        self.gallery_items.get(&gallery_uuid)
    }

    pub fn get_templatable_mcp_server(&self, gallery_uuid: Uuid) -> Option<&TemplatableMCPServer> {
        self.templatable_mcp_servers.get(&gallery_uuid)
    }

    /// Update gallery items from the server response
    pub fn update_gallery_items(
        &mut self,
        templates: Vec<warp_graphql::mcp_gallery_template::MCPGalleryTemplate>,
        ctx: &mut ModelContext<Self>,
    ) {
        let mut gallery_items = HashMap::new();
        let mut templatable_mcp_servers = HashMap::new();

        for gallery_template in templates {
            let Ok(uuid) = Uuid::parse_str(&gallery_template.gallery_item_id) else {
                log::debug!(
                    "Failed to parse uuid for gallery item {}",
                    gallery_template.gallery_item_id
                );
                continue;
            };

            let json_template = JsonTemplate {
                json: gallery_template.json_template.json,
                variables: gallery_template
                    .json_template
                    .variables
                    .into_iter()
                    .map(|v| TemplateVariable {
                        key: v.key,
                        allowed_values: v.allowed_values,
                    })
                    .collect(),
            };

            let gallery_item = GalleryMCPServer::new(
                uuid,
                gallery_template.title,
                gallery_template.description,
                gallery_template.version,
                gallery_template.instructions_in_markdown,
                json_template,
            );

            let Ok(templatable_mcp_server): Result<TemplatableMCPServer, _> =
                gallery_item.clone().try_into()
            else {
                log::debug!("Failed to parse template for gallery item {}", uuid);
                continue;
            };

            gallery_items.insert(uuid, gallery_item);
            templatable_mcp_servers.insert(uuid, templatable_mcp_server);
        }

        self.gallery_items = gallery_items;
        self.templatable_mcp_servers = templatable_mcp_servers;
        self.add_builtin_gallery_items();

        ctx.emit(MCPGalleryManagerEvent::ItemsRefreshed);
    }
}

pub enum MCPGalleryManagerEvent {
    ItemsRefreshed,
}

impl Entity for MCPGalleryManager {
    type Event = MCPGalleryManagerEvent;
}

impl SingletonEntity for MCPGalleryManager {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ai::mcp::templatable::GalleryData;
    use crate::ai::mcp::{JSONTransportType, TemplatableMCPServer};

    #[test]
    fn gitnexus_builtin_gallery_item_is_installable_without_variables() {
        let gitnexus = builtin_gallery_items()
            .into_iter()
            .find(|item| item.uuid() == GITNEXUS_GALLERY_UUID)
            .expect("GitNexus gallery item should exist");

        assert_eq!(gitnexus.title(), "GitNexus");
        assert!(gitnexus
            .instructions_in_markdown()
            .expect("GitNexus should show safety instructions")
            .contains("will not run `gitnexus setup` or index repositories automatically"));

        let templatable = TemplatableMCPServer::try_from(gitnexus)
            .expect("GitNexus gallery item should convert to a templatable MCP server");

        assert_eq!(templatable.name, "GitNexus");
        assert_eq!(
            templatable.gallery_data,
            Some(GalleryData {
                gallery_item_id: GITNEXUS_GALLERY_UUID,
                version: GITNEXUS_GALLERY_VERSION,
            })
        );
        assert!(templatable.template.variables.is_empty());

        let value: serde_json::Value = serde_json::from_str(&templatable.template.json)
            .expect("GitNexus template should be valid JSON");
        let server = value
            .get("GitNexus")
            .expect("GitNexus template should include a GitNexus server");
        let transport: JSONTransportType = serde_json::from_value(server.clone())
            .expect("GitNexus template should parse as an MCP transport");

        match transport {
            JSONTransportType::CLIServer {
                command,
                args,
                env,
                working_directory,
            } => {
                assert_eq!(command, "npx");
                assert_eq!(args, vec!["-y", "gitnexus@latest", "mcp"]);
                assert!(env.is_empty());
                assert_eq!(working_directory, None);
            }
            JSONTransportType::SSEServer { .. } => panic!("GitNexus should use stdio transport"),
        }
    }

    #[cfg(feature = "private_orchestration")]
    #[test]
    fn conductor_builtin_gallery_item_is_installable_without_variables() {
        let conductor = builtin_gallery_items()
            .into_iter()
            .find(|item| item.uuid() == CONDUCTOR_GALLERY_UUID)
            .expect("Conductor gallery item should exist");

        assert_eq!(conductor.title(), "Conductor");
        assert!(conductor
            .instructions_in_markdown()
            .expect("Conductor should show safety instructions")
            .contains("will not auto-enter a repository"));

        let templatable = TemplatableMCPServer::try_from(conductor)
            .expect("Conductor gallery item should convert to a templatable MCP server");

        assert_eq!(templatable.name, "Conductor");
        assert_eq!(
            templatable.gallery_data,
            Some(GalleryData {
                gallery_item_id: CONDUCTOR_GALLERY_UUID,
                version: CONDUCTOR_GALLERY_VERSION,
            })
        );
        assert!(templatable.template.variables.is_empty());

        let value: serde_json::Value = serde_json::from_str(&templatable.template.json)
            .expect("Conductor template should be valid JSON");
        let server = value
            .get("Conductor")
            .expect("Conductor template should include a Conductor server");
        let transport: JSONTransportType = serde_json::from_value(server.clone())
            .expect("Conductor template should parse as an MCP transport");

        match transport {
            JSONTransportType::CLIServer {
                command,
                args,
                env,
                working_directory,
            } => {
                assert_eq!(command, "conductor");
                assert_eq!(args, vec!["mcp", "serve"]);
                assert!(env.is_empty());
                assert_eq!(working_directory, None);
            }
            JSONTransportType::SSEServer { .. } => panic!("Conductor should use stdio transport"),
        }
    }
}
