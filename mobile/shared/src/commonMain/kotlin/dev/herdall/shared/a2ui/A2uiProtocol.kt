package dev.herdall.shared.a2ui

import kotlinx.serialization.Serializable
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonObject

const val A2UI_VERSION = "1.0"
const val MISSION_CONTROL_SURFACE_ID = "mission_control"
const val SESSION_DETAIL_SURFACE_PREFIX = "session_detail:"

@Serializable
data class A2uiMessage(
    val version: String = A2UI_VERSION,
    val createSurface: CreateSurfacePayload? = null,
    val updateComponents: UpdateComponentsPayload? = null,
    val updateDataModel: UpdateDataModelPayload? = null,
    val deleteSurface: DeleteSurfacePayload? = null,
)

@Serializable
data class CreateSurfacePayload(
    val surfaceId: String,
    val catalogId: String,
    val components: List<JsonObject> = emptyList(),
    val dataModel: JsonObject? = null,
)

@Serializable
data class UpdateComponentsPayload(
    val surfaceId: String,
    val components: List<JsonObject> = emptyList(),
)

@Serializable
data class UpdateDataModelPayload(
    val surfaceId: String,
    val path: String,
    val value: JsonElement,
)

@Serializable
data class DeleteSurfacePayload(
    val surfaceId: String,
)

@Serializable
data class CallAgentFunctionEnvelope(
    val version: String = A2UI_VERSION,
    val callAgentFunction: CallAgentFunctionPayload,
)

@Serializable
data class CallAgentFunctionPayload(
    val callId: String,
    val surfaceId: String? = null,
    val function: String,
    val arguments: JsonObject = JsonObject(emptyMap()),
)

@Serializable
data class AgentFunctionResponseEnvelope(
    val version: String = A2UI_VERSION,
    val agentFunctionResponse: AgentFunctionResponsePayload,
)

@Serializable
data class AgentFunctionResponsePayload(
    val callId: String,
    val ok: Boolean,
    val result: JsonElement? = null,
    val error: String? = null,
    val errorCode: String? = null,
)
