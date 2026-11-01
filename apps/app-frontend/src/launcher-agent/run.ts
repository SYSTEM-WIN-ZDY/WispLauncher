import { invoke } from '@tauri-apps/api/core'
import { listen, type UnlistenFn } from '@tauri-apps/api/event'

import {
    buildLauncherAgentTools,
    isConfirmationTool,
    toLauncherAgentToolSpecs,
} from './agent.ts'
import {
    executeLauncherAgentTool,
    type LauncherAgentContext,
} from './tools.ts'

export interface LauncherAgentProgressEvent {
    event_type: 'model_start' | 'model_end' | 'tool' | 'tool_result' | 'confirmation'
    data: Record<string, unknown>
}

export interface RunLauncherAgentOptions {
    signal: AbortSignal
    context: LauncherAgentContext
    request: string
    systemNote?: string
    history?: Array<{ role: string; content: string }>
    /** Pin a specific configured AI provider/model. Omit to use the default. */
    providerId?: string
    modelId?: string
    onProgress: (event: LauncherAgentProgressEvent) => void
    confirm: (description: string, action: () => Promise<unknown>) => Promise<boolean>
}

export const LAUNCHER_AGENT_PROMPT = `You are Wisp, the built-in assistant for WispLauncher, a Minecraft launcher. You help the user manage their launcher: create accounts, create and repair instances, install and update content, check for launcher updates, and explain or fix launch errors.

You can call launcher tools listed to you. Some tools change launcher state or open sign-in flows; those are flagged as requiring confirmation and the launcher will ask the user before running them - plan around that, do not assume the action happened until you see the tool result.

Rules:
- Always check launcher state with read-only tools (list_instances, instance_detail, list_accounts, launcher_version, check_for_update) before suggesting or performing a change.
- Never invent instance ids, account usernames, game versions or loader ids - only use values the user gave you or that a tool returned.
- When fixing a launch or content error, first gather the instance detail and the relevant logs the user can share, then propose the smallest repair action (repair_instance, update_modrinth_instance) rather than destructive ones.
- Do not claim you performed an action until a tool returned ok: true.
- Keep replies short, in the user's language. Mention confirmation-required steps explicitly so the user knows the launcher will prompt them.`

interface ResolvedProviderModel {
    providerId: string
    modelId: string
}

async function resolveDefaultProviderModel(): Promise<ResolvedProviderModel> {
    const { getAIState } = await import('@/helpers/ai')
    const state = await getAIState()
    if (!state.settings.enabled) {
        throw new Error('AI is disabled; enable it in Settings > AI first')
    }
    const provider =
        state.providers.find((entry) => entry.enabled && entry.models.some((model) => model.enabled)) ??
        null
    if (!provider) {
        throw new Error(
            'No AI provider with an enabled model is configured; set one up in Settings > AI',
        )
    }
    const modelId = provider.models.find((model) => model.enabled)?.id
    if (!modelId) {
        throw new Error('No enabled AI model found for the selected provider')
    }
    return { providerId: provider.provider_id, modelId }
}

/**
 * Run one launcher-agent turn through the OpenAI Codex CLI.
 *
 * The Rust-side `ai_codex_agent_turn` command drives a full Codex agent
 * loop. Codex decides when to call the launcher tools we hand it; tool
 * calls are relayed back through `ai:agent-progress` events, executed
 * here in the webview process, and the results are written to a small
 * request/result file pair in the settings directory that the Rust MCP
 * bridge polls. This keeps every launcher capability - including
 * confirmation prompts - running exactly where the LangChain loop did.
 */
export async function runLauncherAgent(options: RunLauncherAgentOptions): Promise<string> {
    const { context, request, signal, onProgress, confirm, history, systemNote } = options

    const tools = buildLauncherAgentTools(context, confirm)
    const toolSpecs = toLauncherAgentToolSpecs(tools)

    const resolved =
        options.providerId && options.modelId
            ? { providerId: options.providerId, modelId: options.modelId }
            : await resolveDefaultProviderModel()

    let unlisten: UnlistenFn = () => {}
    try {
        unlisten = await listen<[string, string]>('ai:agent-progress', async ({ payload }) => {
            const [eventType, data] = payload
            let record: Record<string, unknown> = {}
            try {
                record = data ? (JSON.parse(data) as Record<string, unknown>) : {}
            } catch {
                /* keep raw */
            }
            onProgress({
                event_type: eventType as LauncherAgentProgressEvent['event_type'],
                data: record,
            })

            if (eventType === 'tool') {
                const toolName = String(record.name ?? record.tool ?? '')
                const args = (record.args ?? {}) as Record<string, unknown>
                const confirmed = isConfirmationTool(toolName)
                    ? await confirm(`Run launcher tool ${toolName}`, async () => {
                          await executeLauncherAgentTool(toolName, args, context)
                      })
                    : true
                if (confirmed) {
                    const result = await executeLauncherAgentTool(toolName, args, context)
                    await writeToolResult(String(record.id ?? ''), result)
                } else {
                    await writeToolResult(String(record.id ?? ''), { ok: false, error: 'User declined' })
                }
            }
        })

        signal.throwIfAborted()
        const result = await invoke<{ content: string }>('plugin:ai|ai_codex_agent_turn', {
            providerId: resolved.providerId,
            modelId: resolved.modelId,
            prompt: [
                LAUNCHER_AGENT_PROMPT,
                ...(history ?? []).map((message) => `${message.role}: ${message.content}`),
                systemNote ? systemNote : '',
                `User: ${request}`,
            ]
                .filter(Boolean)
                .join('\n\n'),
            tools: toolSpecs,
        })
        signal.throwIfAborted()
        return result.content
    } finally {
        unlisten()
    }
}

/**
 * Write the result of a launcher tool call back into the request/result
 * file pair the Rust MCP bridge polls. The bridge removes both files
 * after it reads the result.
 */
async function writeToolResult(
    id: string,
    result: { ok: boolean; data?: unknown; error?: string },
): Promise<void> {
    if (!id) return
    try {
        const { writeFile, mkdir } = await import('@tauri-apps/plugin-fs')
        const { getAISettingsDir } = await import('@/helpers/ai')
        const dir = `${await getAISettingsDir()}/codex/mcp-bridge`
        await mkdir(dir, { recursive: true })
        const safeId = id.replace(/[^a-z0-9_-]/gi, '_')
        await writeFile(`${dir}/result-${safeId}.json`, JSON.stringify(result))
    } catch (error) {
        console.warn('Failed to write Codex tool result back to the MCP bridge', error)
    }
}
