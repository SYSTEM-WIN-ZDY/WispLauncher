import { invoke } from '@tauri-apps/api/core'

import { getAIState } from '@/helpers/ai'

export interface ChatMessageLite {
    role: string
    content: string
    tool_calls?: Array<{ id: string; name: string; args: Record<string, unknown> }>
    tool_call_id?: string
}

export interface ChatToolSpec {
    type?: string
    function?: Record<string, unknown>
    [key: string]: unknown
}

export interface LauncherAgentChatTurnOptions {
    providerId?: string
    modelId?: string
}

export interface LauncherAgentChatResult {
    content: string
    tool_calls?: Array<{ id: string; name: string; args: Record<string, unknown> }>
}

/**
 * One chat turn through the launcher's configured AI provider, with
 * optional tool schemas. The Rust side forwards the turn to the model's
 * endpoint and returns its reply, including any tool calls the model
 * emitted; the frontend agent loop then executes those against
 * `launcherAgentTools` and feeds the results back on the next turn.
 */
export async function launcherAgentChatWithTools(
    messages: ChatMessageLite[],
    tools: ChatToolSpec[],
    options: LauncherAgentChatTurnOptions = {},
): Promise<LauncherAgentChatResult> {
    const state = await getAIState()
    if (!state.settings.enabled) {
        throw new Error('AI is disabled; enable it in Settings > AI first')
    }

    let provider: (typeof state.providers)[number] | null = null
    if (options.providerId && options.modelId) {
        provider = state.providers.find((entry) => entry.provider_id === options.providerId) ?? null
        if (!provider?.enabled) {
            throw new Error(`AI provider ${options.providerId} is not enabled`)
        }
        if (!provider.models.some((model) => model.enabled && model.id === options.modelId)) {
            throw new Error(
                `AI model ${options.modelId} is not enabled for ${provider.custom_name ?? provider.provider_id}`,
            )
        }
    } else {
        provider =
            state.providers.find(
                (entry) => entry.enabled && entry.models.some((model) => model.enabled),
            ) ?? null
        if (!provider) {
            throw new Error(
                'No AI provider with an enabled model is configured; set one up in Settings > AI',
            )
        }
    }

    const providerId = options.providerId ?? provider.provider_id
    const modelId = options.modelId ?? provider.models.find((model) => model.enabled)?.id
    if (!modelId) {
        throw new Error('No enabled AI model found for the selected provider')
    }

    const response = await invoke<{
        content: string | unknown
        tool_calls?: Array<{ id: string; name: string; args: Record<string, unknown> }>
    }>('plugin:ai|ai_chat_turn', {
        providerId,
        modelId,
        turn: {
            messages: messages.map((message) => ({
                role: message.role,
                content: message.content,
                tool_calls: (message.tool_calls ?? []).map((call) => ({
                    id: call.id,
                    name: call.name,
                    args: call.args,
                })),
                tool_call_id: message.tool_call_id ?? null,
                opaque: null,
            })),
            tools: tools.map((tool) => ({ type: 'function', function: tool })),
        },
    })

    const result: LauncherAgentChatResult = {
        content:
            typeof response.content === 'string' ? response.content : JSON.stringify(response.content),
    }
    if (response.tool_calls?.length) {
        result.tool_calls = response.tool_calls
    }
    return result
}
