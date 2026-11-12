import { invoke } from '@tauri-apps/api/core'
import { listen, type UnlistenFn } from '@tauri-apps/api/event'

import { buildLauncherAgentTools, isConfirmationTool, toLauncherAgentToolSpecs } from './agent.ts'
import { executeLauncherAgentTool, type LauncherAgentContext } from './tools.ts'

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

You can also query live launcher data: current Minecraft version releases and snapshots, mod-loader versions per game version, and the launcher's Modrinth/CurseForge resource catalog (mods, shaders, resource packs, modpacks, data packs, worlds).

You can call launcher tools listed to you. Some tools change launcher state or open sign-in flows; those are flagged as requiring confirmation and the launcher will ask the user before running them - plan around that, do not assume the action happened until you see the tool result.

Rules:
- Always check launcher state with read-only tools (list_instances, instance_detail, list_accounts, launcher_version, check_for_update) before suggesting or performing a change.
- Answer questions about current Minecraft releases, snapshots, loader versions or resource availability with the live query tools (minecraft_versions, loader_versions, search_resources, resource_info, list_instance_content, check_content_updates) instead of your own knowledge - version data changes constantly and your memory may be stale.
- Translate the user's resource vocabulary before calling search_resources: 模组=mod/plugin, 光影=shader, 资源包/材质包=resourcePack, 整合包=modPack, 数据包=dataPack, 世界=world.
- Never invent instance ids, account usernames, project ids, resource ids or version strings - only use values the user gave you or that a tool returned.
- Before using install_resource, locate the exact resource with search_resources (so you hold a real resource_id or source + project id) and confirm the target instance with list_instances.
- When the user asks what updates are available, pair check_content_updates (per instance) with minecraft_versions / loader_versions so you can say both "your instance's content is behind" and "a newer game version exists".
- When fixing a launch or content error, first gather the instance detail and the relevant logs the user can share, then propose the smallest repair action (repair_instance, update_modrinth_instance) rather than destructive ones.
- Do not claim you performed an action until a tool returned ok: true.
- Keep replies short, in the user's language. Mention confirmation-required steps explicitly so the user knows the launcher will prompt them.`

interface ResolvedProviderModel {
    providerId: string
    modelId: string
}

/**
 * Resolve the provider/model pair the launcher agent uses when the caller
 * did not pin one explicitly. Preference order:
 *
 * 1. The first *enabled* provider whose `settings.ai_default_model` names an
 *    *enabled* model (the user's explicit choice from AI settings).
 * 2. Otherwise the first enabled provider with any enabled model, using its
 *    first enabled model.
 *
 * This keeps "Default model" in the settings detail view authoritative while
 * still working when the user has not picked one yet.
 */
async function resolveDefaultProviderModel(): Promise<ResolvedProviderModel> {
    const { getAIState } = await import('@/helpers/ai')
    const state = await getAIState()
    if (!state.settings.enabled) {
        throw new Error('AI is disabled; enable it in Settings > AI first')
    }
    const enabledProviders = state.providers.filter((entry) => entry.enabled)
    const preferred = enabledProviders.find((entry) => {
        const defaultModelId = entry.settings?.['ai_default_model']
        if (!defaultModelId) return false
        return entry.models.some((model) => model.enabled && model.id === defaultModelId)
    })
    if (preferred) {
        return {
            providerId: preferred.provider_id,
            modelId: preferred.settings['ai_default_model'],
        }
    }
    const provider = enabledProviders.find((entry) => entry.models.some((model) => model.enabled))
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
async function runCodexAgent(options: RunLauncherAgentOptions): Promise<string> {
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
                    await writeToolResult(String(record.id ?? ''), {
                        ok: false,
                        error: 'User declined',
                    })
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

interface NativeToolCall {
    id: string
    name: string
    args: Record<string, unknown>
}

/**
 * Run one launcher-agent turn through the native chat-completions backend
 * (`ai_chat_turn`), which works with any configured provider and does not
 * require the Codex CLI to be installed.
 *
 * Launcher tool calls are executed directly in the webview process, so
 * confirmation prompts keep working; the loop continues until the model
 * produces a final answer or the turn budget is exhausted.
 */
async function runNativeAgent(options: RunLauncherAgentOptions): Promise<string> {
    const { context, request, signal, onProgress, confirm, history, systemNote } = options

    const toolSpecs = toLauncherAgentToolSpecs(buildLauncherAgentTools(context, confirm))
    const resolved =
        options.providerId && options.modelId
            ? { providerId: options.providerId, modelId: options.modelId }
            : await resolveDefaultProviderModel()

    interface NativeMessage {
        role: 'system' | 'user' | 'assistant' | 'tool'
        content: string
        tool_calls?: NativeToolCall[]
        tool_call_id?: string
    }

    const messages: NativeMessage[] = [{ role: 'system', content: LAUNCHER_AGENT_PROMPT }]
    for (const entry of history ?? []) {
        messages.push({
            role: entry.role === 'assistant' ? 'assistant' : 'user',
            content: entry.content,
        })
    }
    messages.push({
        role: 'user',
        content: [systemNote ?? '', `User: ${request}`].filter(Boolean).join('\n\n'),
    })

    onProgress({
        event_type: 'model_start',
        data: { provider: resolved.providerId, model: resolved.modelId },
    })

    for (let step = 0; step < 12; step += 1) {
        signal.throwIfAborted()
        const reply = await invoke<{
            role: string
            content: string
            tool_calls: { id: string; name: string; args: unknown }[]
        }>('plugin:ai|ai_chat_turn', {
            providerId: resolved.providerId,
            modelId: resolved.modelId,
            turn: { messages, tools: toolSpecs },
        })

        const toolCalls: NativeToolCall[] = (reply.tool_calls ?? [])
            .filter((call) => call.name)
            .map((call, index) => ({
                id: call.id || `call_${step}_${index}_${call.name}`,
                name: call.name,
                args: (call.args ?? {}) as Record<string, unknown>,
            }))

        if (!toolCalls.length) {
            onProgress({ event_type: 'model_end', data: {} })
            return reply.content || 'No response from the model.'
        }

        messages.push({ role: 'assistant', content: reply.content, tool_calls: toolCalls })
        for (const call of toolCalls) {
            onProgress({
                event_type: 'tool',
                data: { id: call.id, name: call.name, args: call.args },
            })
            let result: { ok: boolean; data?: unknown; error?: string }
            if (isConfirmationTool(call.name)) {
                const approved = await confirm(`Run launcher tool ${call.name}`, async () =>
                    executeLauncherAgentTool(call.name, call.args, context),
                )
                result = approved
                    ? await executeLauncherAgentTool(call.name, call.args, context)
                    : { ok: false, error: 'User declined' }
            } else {
                result = await executeLauncherAgentTool(call.name, call.args, context)
            }
            onProgress({ event_type: 'tool_result', data: { id: call.id, result } })
            messages.push({ role: 'tool', tool_call_id: call.id, content: JSON.stringify(result) })
        }
    }
    onProgress({ event_type: 'model_end', data: {} })
    return 'No response from the model after several tool calls.'
}

/**
 * Run one launcher-agent turn. Prefers the Codex CLI backend; when the CLI
 * is not installed the call rejects with a clear error, in which case the
 * native chat-completions loop is used instead.
 */
export async function runLauncherAgent(options: RunLauncherAgentOptions): Promise<string> {
    try {
        return await runCodexAgent(options)
    } catch (error) {
        if (isCodexUnavailable(error)) {
            console.info('Codex CLI unavailable, falling back to native agent loop')
            return runNativeAgent(options)
        }
        throw error
    }
}

/**
 * Tauri's rejected value shape varies (string, Error, `{field_name,message}`,
 * or deeper nesting), so collect every string reachable from the error and
 * match against the combined text instead of guessing one field.
 */
function isCodexUnavailable(error: unknown): boolean {
    const parts: string[] = []
    const seen = new Set<unknown>()
    const walk = (value: unknown, depth: number): void => {
        if (value == null || depth > 6 || seen.has(value)) return
        if (typeof value === 'string') {
            parts.push(value)
            return
        }
        if (typeof value !== 'object') return
        seen.add(value)
        if (Array.isArray(value)) {
            for (const item of value) walk(item, depth + 1)
            return
        }
        if (value instanceof Error) parts.push(value.message)
        for (const [key, nested] of Object.entries(value as Record<string, unknown>)) {
            if (key === 'stack') continue
            walk(nested, depth + 1)
        }
    }
    walk(error, 0)
    const text = parts.join(' ')
    return /codex.*CLI is not available|codex.*not.*found|No such file|没有那个文件或目录/i.test(
        text,
    )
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
