pub mod projector;

use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const A2UI_VERSION: &str = "1.0";
pub const HERDALL_CATALOG_ID: &str = "https://herdall.dev/a2ui/v1_0/catalog.json";
pub const MISSION_CONTROL_SURFACE_ID: &str = "mission_control";
pub const SESSION_DETAIL_SURFACE_PREFIX: &str = "session_detail:";

/// Top-level A2UI v1.0 agent-to-renderer wire message envelope.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct A2uiMessage {
    pub version: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub create_surface: Option<CreateSurfacePayload>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub update_components: Option<UpdateComponentsPayload>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub update_data_model: Option<UpdateDataModelPayload>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub delete_surface: Option<DeleteSurfacePayload>,
}

impl A2uiMessage {
    pub fn create_surface(payload: CreateSurfacePayload) -> Self {
        Self {
            version: A2UI_VERSION.to_string(),
            create_surface: Some(payload),
            update_components: None,
            update_data_model: None,
            delete_surface: None,
        }
    }

    pub fn update_components(surface_id: impl Into<String>, components: Vec<Value>) -> Self {
        Self {
            version: A2UI_VERSION.to_string(),
            create_surface: None,
            update_components: Some(UpdateComponentsPayload {
                surface_id: surface_id.into(),
                components,
            }),
            update_data_model: None,
            delete_surface: None,
        }
    }

    pub fn update_data_model(
        surface_id: impl Into<String>,
        path: impl Into<String>,
        value: Value,
    ) -> Self {
        Self {
            version: A2UI_VERSION.to_string(),
            create_surface: None,
            update_components: None,
            update_data_model: Some(UpdateDataModelPayload {
                surface_id: surface_id.into(),
                path: path.into(),
                value,
            }),
            delete_surface: None,
        }
    }

    pub fn delete_surface(surface_id: impl Into<String>) -> Self {
        Self {
            version: A2UI_VERSION.to_string(),
            create_surface: None,
            update_components: None,
            update_data_model: None,
            delete_surface: Some(DeleteSurfacePayload {
                surface_id: surface_id.into(),
            }),
        }
    }

    pub fn sse_event_name(&self) -> &'static str {
        if self.create_surface.is_some() {
            "createSurface"
        } else if self.update_components.is_some() {
            "updateComponents"
        } else if self.update_data_model.is_some() {
            "updateDataModel"
        } else if self.delete_surface.is_some() {
            "deleteSurface"
        } else {
            "a2ui"
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateSurfacePayload {
    pub surface_id: String,
    pub catalog_id: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub components: Vec<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub data_model: Option<Value>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateComponentsPayload {
    pub surface_id: String,
    pub components: Vec<Value>,
}

/// A2UI v1.0 `updateDataModel` payload. `value` is ALWAYS serialized (including `null` for deletion).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateDataModelPayload {
    pub surface_id: String,
    pub path: String,
    pub value: Value,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeleteSurfacePayload {
    pub surface_id: String,
}

/// A2UI v1.0 renderer-to-agent `callAgentFunction` request envelope.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CallAgentFunctionEnvelope {
    pub version: String,
    pub call_agent_function: CallAgentFunctionPayload,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CallAgentFunctionPayload {
    pub call_id: String,
    #[serde(default)]
    pub surface_id: Option<String>,
    pub function: String,
    #[serde(default)]
    pub arguments: Value,
}

/// A2UI v1.0 `agentFunctionResponse` envelope.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentFunctionResponseEnvelope {
    pub version: String,
    pub agent_function_response: AgentFunctionResponsePayload,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentFunctionResponsePayload {
    pub call_id: String,
    pub ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub result: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// One of `phone_error`; `error` stays for apps that do not know the codes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error_code: Option<String>,
}

impl AgentFunctionResponseEnvelope {
    pub fn ok(call_id: impl Into<String>, result: Value) -> Self {
        Self {
            version: A2UI_VERSION.to_string(),
            agent_function_response: AgentFunctionResponsePayload {
                call_id: call_id.into(),
                ok: true,
                result: Some(result),
                error: None,
                error_code: None,
            },
        }
    }

    pub fn err(call_id: impl Into<String>, code: &str, error: impl Into<String>) -> Self {
        Self {
            version: A2UI_VERSION.to_string(),
            agent_function_response: AgentFunctionResponsePayload {
                call_id: call_id.into(),
                ok: false,
                result: None,
                error: Some(error.into()),
                error_code: Some(code.to_string()),
            },
        }
    }
}

/// Escapes a single JSON Pointer (RFC 6901) reference token (`~` -> `~0`, `/` -> `~1`).
pub fn escape_json_pointer_segment(seg: &str) -> String {
    seg.replace('~', "~0").replace('/', "~1")
}

pub fn session_detail_surface_id(session_key: &str) -> String {
    format!("{SESSION_DETAIL_SURFACE_PREFIX}{session_key}")
}
