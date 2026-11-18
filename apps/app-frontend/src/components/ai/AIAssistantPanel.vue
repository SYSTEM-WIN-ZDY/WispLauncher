<script setup lang="ts">
import {
    CheckIcon,
    CircleAlertIcon,
    CopyIcon,
    PackageIcon,
    PlusIcon,
    RocketIcon,
    SearchIcon,
    SendIcon,
    SettingsIcon,
    SparklesIcon,
    SpinnerIcon,
    SquareIcon,
    WrenchIcon,
    XIcon,
} from '@modrinth/assets'
import { Button, Combobox, defineMessages, type MessageDescriptor, useVIntl } from '@modrinth/ui'
import { renderHighlightedString } from '@modrinth/utils'
import { type Component, computed, nextTick, onMounted, onUnmounted, ref, watch } from 'vue'
import { useRouter } from 'vue-router'

import { type AIState, getAIState } from '@/helpers/ai'
import {
    type ConversationEntry,
    type ConversationOperation,
    conversationTitle,
    getAIConversation,
    removeAIConversation,
    upsertAIConversation,
} from '@/helpers/ai-conversations'
import { list } from '@/helpers/instance'
import type { GameInstance } from '@/helpers/types'
import { runLauncherAgent } from '@/launcher-agent/run'

const { formatMessage } = useVIntl()
const router = useRouter()

const messages = defineMessages({
    title: {
        id: 'app.home.ai.title',
        defaultMessage: 'Wisp',
    },
    placeholder: {
        id: 'app.home.ai.placeholder',
        defaultMessage: 'Ask about instances, mods or errors…',
    },
    send: {
        id: 'app.home.ai.send',
        defaultMessage: 'Send',
    },
    stop: {
        id: 'app.home.ai.stop',
        defaultMessage: 'Stop',
    },
    greeting: {
        id: 'app.home.ai.greeting',
        defaultMessage: 'What can I help you with?',
    },
    editHint: {
        id: 'app.home.ai.edit-hint',
        defaultMessage:
            'Create instances, install mods, query live versions and resources, and fix launch errors.',
    },
    thinking: {
        id: 'app.home.ai.thinking',
        defaultMessage: 'Thinking…',
    },
    working: {
        id: 'app.home.ai.working',
        defaultMessage: 'Working…',
    },
    copy: {
        id: 'app.home.ai.copy',
        defaultMessage: 'Copy',
    },
    copied: {
        id: 'app.home.ai.copied',
        defaultMessage: 'Copied',
    },
    stopped: {
        id: 'app.home.ai.stopped',
        defaultMessage: 'Stopped.',
    },
    confirmTitle: {
        id: 'app.home.ai.confirm-title',
        defaultMessage: 'Run this action?',
    },
    confirmBody: {
        id: 'app.home.ai.confirm-body',
        defaultMessage: 'Wisp wants to make a change to your launcher:',
    },
    confirmRun: {
        id: 'app.home.ai.confirm-run',
        defaultMessage: 'Run',
    },
    confirmCancel: {
        id: 'app.home.ai.confirm-cancel',
        defaultMessage: 'Cancel',
    },
    suggestionInstance: {
        id: 'app.home.ai.suggestion.instance',
        defaultMessage: 'Create an instance',
    },
    suggestionVersions: {
        id: 'app.home.ai.suggestion.versions',
        defaultMessage: 'Check Minecraft versions',
    },
    suggestionResources: {
        id: 'app.home.ai.suggestion.resources',
        defaultMessage: 'Query mod loaders',
    },
    suggestionMods: {
        id: 'app.home.ai.suggestion.mods',
        defaultMessage: 'Install a shader pack',
    },
    suggestionRepair: {
        id: 'app.home.ai.suggestion.repair',
        defaultMessage: 'Fix an error',
    },
    openSettings: {
        id: 'app.home.ai.open-settings',
        defaultMessage: 'AI settings',
    },
    configurePrompt: {
        id: 'app.home.ai.configure-prompt',
        defaultMessage: 'Set up a model in AI settings',
    },
    error: {
        id: 'app.home.ai.error',
        defaultMessage: 'Something went wrong',
    },
    errorNoProvider: {
        id: 'app.home.ai.error-no-provider',
        defaultMessage: 'No AI model is set up yet.',
    },
    errorNoCredential: {
        id: 'app.home.ai.error-no-credential',
        defaultMessage: '{provider} has no API key saved.',
        description: '{provider} = provider display name',
    },
    errorNetwork: {
        id: 'app.home.ai.error-network',
        defaultMessage: 'Could not reach the AI provider.',
    },
    errorOther: {
        id: 'app.home.ai.error-other',
        defaultMessage: 'Something went wrong:',
    },
    openSettingsCta: {
        id: 'app.home.ai.open-settings-cta',
        defaultMessage: 'Open AI settings',
    },
    modelSelect: {
        id: 'app.home.ai.model-select',
        defaultMessage: 'Model',
    },
    modelAuto: {
        id: 'app.home.ai.model-auto',
        defaultMessage: 'Auto (default model)',
    },
    toolListInstances: {
        id: 'app.home.ai.tool.list-instances',
        defaultMessage: 'List instances',
    },
    toolInstanceDetail: {
        id: 'app.home.ai.tool.instance-detail',
        defaultMessage: 'Read instance details',
    },
    toolListAccounts: {
        id: 'app.home.ai.tool.list-accounts',
        defaultMessage: 'List accounts',
    },
    toolLauncherVersion: {
        id: 'app.home.ai.tool.launcher-version',
        defaultMessage: 'Read launcher version',
    },
    toolCheckForUpdate: {
        id: 'app.home.ai.tool.check-for-update',
        defaultMessage: 'Check for a launcher update',
    },
    toolCreateOfflineAccount: {
        id: 'app.home.ai.tool.create-offline-account',
        defaultMessage: 'Create offline account',
    },
    toolSignInMicrosoft: {
        id: 'app.home.ai.tool.sign-in-microsoft',
        defaultMessage: 'Sign in with Microsoft',
    },
    toolSignInDevice: {
        id: 'app.home.ai.tool.sign-in-device',
        defaultMessage: 'Sign in with a device code',
    },
    toolSignInMojang: {
        id: 'app.home.ai.tool.sign-in-mojang',
        defaultMessage: 'Sign in with Mojang',
    },
    toolSetDefaultAccount: {
        id: 'app.home.ai.tool.set-default-account',
        defaultMessage: 'Set the default account',
    },
    toolRemoveAccount: {
        id: 'app.home.ai.tool.remove-account',
        defaultMessage: 'Remove an account',
    },
    toolCreateInstance: {
        id: 'app.home.ai.tool.create-instance',
        defaultMessage: 'Create an instance',
    },
    toolUpdateInstance: {
        id: 'app.home.ai.tool.update-instance',
        defaultMessage: 'Update instance content',
    },
    toolRepairInstance: {
        id: 'app.home.ai.tool.repair-instance',
        defaultMessage: 'Repair an instance',
    },
    toolUpdateLauncher: {
        id: 'app.home.ai.tool.update-launcher',
        defaultMessage: 'Update the launcher',
    },
    toolMinecraftVersions: {
        id: 'app.home.ai.tool.minecraft-versions',
        defaultMessage: 'Query Minecraft versions',
    },
    toolLoaderVersions: {
        id: 'app.home.ai.tool.loader-versions',
        defaultMessage: 'Query loader versions',
    },
    toolSearchResources: {
        id: 'app.home.ai.tool.search-resources',
        defaultMessage: 'Search resources',
    },
    toolResourceInfo: {
        id: 'app.home.ai.tool.resource-info',
        defaultMessage: 'Read resource details',
    },
    toolListInstanceContent: {
        id: 'app.home.ai.tool.list-instance-content',
        defaultMessage: 'List instance content',
    },
    toolCheckContentUpdates: {
        id: 'app.home.ai.tool.check-content-updates',
        defaultMessage: 'Check content updates',
    },
    toolInstallResource: {
        id: 'app.home.ai.tool.install-resource',
        defaultMessage: 'Install a resource',
    },
    newChat: {
        id: 'app.home.ai.new-chat',
        defaultMessage: 'New chat',
    },
    operationsHeader: {
        id: 'app.home.ai.operations-header',
        defaultMessage: 'Operations',
    },
    modelAutoShort: {
        id: 'app.home.ai.model-auto-short',
        defaultMessage: 'Auto',
    },
})

interface PendingConfirmation {
    description: string
    action: () => Promise<unknown>
    resolve: (approved: boolean) => void
}

/** One launcher tool call, rendered as a row in the turn's operation log. */
type Operation = ConversationOperation

interface ChatEntry extends ConversationEntry {
    /** Stable identity for list reconciliation; never persisted. */
    id: string
    /** True while the model is still producing this turn. */
    pending?: boolean
}

interface Suggestion {
    icon: Component
    label: string
    prompt: string
}

const input = ref('')
const busy = ref(false)
const entries = ref<ChatEntry[]>([])
const pendingConfirmation = ref<PendingConfirmation | null>(null)
const status = ref<'idle' | 'thinking' | 'working'>('idle')
const copiedId = ref<string | null>(null)
const conversationId = ref(crypto.randomUUID())

const emit = defineEmits<{
    /** The conversation the panel is now showing, so the history sidebar can track the active row. */
    (event: 'conversation-change', id: string): void
}>()

const inputRef = ref<HTMLTextAreaElement>()
const listRef = ref<HTMLElement>()
let controller: AbortController | null = null
let copyTimer: ReturnType<typeof setTimeout> | null = null

const suggestions = computed<Suggestion[]>(() => [
    {
        icon: PlusIcon,
        label: formatMessage(messages.suggestionInstance),
        prompt: 'Create a new instance for me.',
    },
    {
        icon: RocketIcon,
        label: formatMessage(messages.suggestionVersions),
        prompt: "What's the latest Minecraft version, and which of my instances are behind it?",
    },
    {
        icon: SearchIcon,
        label: formatMessage(messages.suggestionResources),
        prompt: 'What mod loaders are available for the latest Minecraft, and which is the most stable?',
    },
    {
        icon: PackageIcon,
        label: formatMessage(messages.suggestionMods),
        prompt: 'Help me find and install a popular shader pack into one of my instances.',
    },
    {
        icon: WrenchIcon,
        label: formatMessage(messages.suggestionRepair),
        prompt: 'Help me fix a launch error.',
    },
])

const statusText = computed(() =>
    formatMessage(status.value === 'working' ? messages.working : messages.thinking),
)

const aiState = ref<AIState | null>(null)
const hasModels = computed(() => {
    const providers = aiState.value?.providers ?? []
    return providers.some(
        (provider) => provider.enabled && provider.models.some((model) => model.enabled),
    )
})

/**
 * Model selection for the chat composer. Empty string means "auto": the agent
 * resolves the per-provider default model (or the first enabled model).
 */
const selectedModel = ref<{ providerId: string; modelId: string } | null>(null)

const modelOptions = computed(() => {
    const providers = aiState.value?.providers ?? []
    const options: { value: string; label: string }[] = []
    for (const provider of providers) {
        if (!provider.enabled) continue
        const providerLabel = provider.custom_name || provider.provider_id
        for (const model of provider.models) {
            if (!model.enabled) continue
            options.push({
                value: `${provider.provider_id}::${model.id}`,
                label: `${providerLabel} · ${model.name || model.id}`,
            })
        }
    }
    return options
})
const selectedModelValue = computed({
    get: () =>
        selectedModel.value
            ? `${selectedModel.value.providerId}::${selectedModel.value.modelId}`
            : '',
    set: (value: string) => {
        selectedModel.value = value
            ? (() => {
                  const [providerId, modelId] = value.split('::')
                  return { providerId, modelId }
              })()
            : null
    },
})

/** Compact label for the composer's model pill: "Auto" or just the model name. */
const modelShortLabel = computed(() => {
    if (!selectedModel.value) return formatMessage(messages.modelAutoShort)
    const { providerId, modelId } = selectedModel.value
    const provider = aiState.value?.providers.find((entry) => entry.provider_id === providerId)
    const model = provider?.models.find((entry) => entry.id === modelId)
    return model?.name || model?.id || modelId
})

async function loadAIModels() {
    try {
        aiState.value = await getAIState()
    } catch {
        aiState.value = null
    }
}

function openAISettings() {
    void router.push('/settings#ai')
}

/** Instances loaded for the current session; lets operations resolve ids to names. */
const instances = ref<GameInstance[]>([])

const TOOL_LABELS: Record<string, MessageDescriptor> = {
    list_instances: messages.toolListInstances,
    instance_detail: messages.toolInstanceDetail,
    list_accounts: messages.toolListAccounts,
    launcher_version: messages.toolLauncherVersion,
    check_for_update: messages.toolCheckForUpdate,
    create_offline_account: messages.toolCreateOfflineAccount,
    sign_in_microsoft: messages.toolSignInMicrosoft,
    sign_in_device: messages.toolSignInDevice,
    sign_in_mojang: messages.toolSignInMojang,
    set_default_account: messages.toolSetDefaultAccount,
    remove_account: messages.toolRemoveAccount,
    create_instance: messages.toolCreateInstance,
    update_modrinth_instance: messages.toolUpdateInstance,
    repair_instance: messages.toolRepairInstance,
    update_launcher: messages.toolUpdateLauncher,
    minecraft_versions: messages.toolMinecraftVersions,
    loader_versions: messages.toolLoaderVersions,
    search_resources: messages.toolSearchResources,
    resource_info: messages.toolResourceInfo,
    list_instance_content: messages.toolListInstanceContent,
    check_content_updates: messages.toolCheckContentUpdates,
    install_resource: messages.toolInstallResource,
}

function operationLabel(name: string): string {
    const descriptor = TOOL_LABELS[name]
    return descriptor ? formatMessage(descriptor) : name
}

/**
 * The subject an operation acts on, so a row reads "Repair an instance ·
 * Better MC" instead of repeating an opaque instance id.
 */
function operationDetail(name: string, args: Record<string, unknown>): string | undefined {
    const instanceId = typeof args.instance_id === 'string' ? args.instance_id : ''
    if (instanceId) {
        return instances.value.find((entry) => entry.id === instanceId)?.name ?? instanceId
    }

    if (name === 'create_instance') {
        const parts = [args.name, args.game_version, args.loader].filter(
            (value): value is string => typeof value === 'string' && value.length > 0,
        )
        return parts.length ? parts.join(' · ') : undefined
    }

    if (name === 'loader_versions') {
        const parts = [args.game_version, args.loader].filter(
            (value): value is string => typeof value === 'string' && value.length > 0,
        )
        return parts.length ? parts.join(' · ') : undefined
    }

    if (name === 'search_resources' && typeof args.query === 'string' && args.query) {
        return args.query
    }

    if (name === 'resource_info') {
        const subject =
            typeof args.project === 'string' && args.project
                ? args.project
                : typeof args.resource_id === 'string'
                  ? args.resource_id
                  : ''
        if (!subject) return undefined
        return typeof args.source === 'string' ? `${args.source} · ${subject}` : subject
    }

    const username = args.username
    if (
        (name === 'create_offline_account' ||
            name === 'set_default_account' ||
            name === 'remove_account') &&
        typeof username === 'string' &&
        username
    ) {
        return username
    }
    return undefined
}

type ErrorKindKey = 'errorNoProvider' | 'errorNoCredential' | 'errorNetwork' | 'errorOther'

function providerDisplayName(providerId: string): string {
    return (
        aiState.value?.providers.find((provider) => provider.provider_id === providerId)
            ?.custom_name ?? providerId
    )
}

/**
 * Classify an error thrown by `runLauncherAgent` (or its underlying
 * `ai_chat_turn` invoke) into a known category so the UI can show a
 * specific, actionable hint instead of a raw `[object Object]`.
 *
 * Tauri rejects `Err(thiseus::Error)` as a serialized
 * `{ field_name, message }` object; `message` carries the Rust
 * `user_facing_message()` text, which for the AI path is one of:
 * - "Invalid input: No AI provider with an enabled model is configured..."
 * - "Invalid input: Configure credentials for <Provider> before using LogAgent"
 * - a network/transport error from reqwest
 */
function classifyError(error: unknown): {
    key: ErrorKindKey
    detail: string
    providerName?: string
    action: 'settings' | 'none'
} {
    let message = ''
    if (typeof error === 'string') {
        message = error
    } else if (error instanceof Error) {
        message = error.message
    } else if (error && typeof error === 'object') {
        const record = error as Record<string, unknown>
        const raw = record.message ?? record.error ?? record.reason
        if (typeof raw === 'string') message = raw
        else if (raw && typeof raw === 'object') {
            const nested = raw as Record<string, unknown>
            if (typeof nested.message === 'string') message = nested.message
            else if (typeof nested.error === 'string') message = nested.error
        }
        if (!message) {
            try {
                const serialized = JSON.stringify(error)
                if (serialized && serialized !== '{}') message = serialized
            } catch {
                /* ignore */
            }
        }
    }

    if (!message || message === 'Unknown error') {
        return { key: 'errorOther', detail: '', action: 'none' }
    }

    const trimmed = message.trim()

    // "No AI provider with an enabled model is configured; set one up in Settings > AI"
    // "AI is disabled; enable it in Settings > AI first"
    if (/no ai provider|no enabled ai model|ai is disabled/i.test(trimmed)) {
        return { key: 'errorNoProvider', detail: trimmed, action: 'settings' }
    }

    // "Configure credentials for <Name> before using LogAgent"
    const credentialMatch = trimmed.match(/configure credentials for (\w+)/i)
    if (credentialMatch) {
        const providerId = credentialMatch[1].toLowerCase()
        return {
            key: 'errorNoCredential',
            detail: trimmed,
            providerName: providerDisplayName(providerId),
            action: 'settings',
        }
    }

    // "AI provider <id> is not enabled" / "AI model <id> is not enabled for ..."
    if (/^ai (provider|model) .+ is not enabled/i.test(trimmed)) {
        return { key: 'errorNoCredential', detail: trimmed, action: 'settings' }
    }

    // Network / transport errors from reqwest or the streaming reader
    if (
        /connect|timeout|dns|network|socket|tls|http \d{3}|econn|eprotocol|fetch|reqwest|connection reset|connection refused|stream|refused/i.test(
            trimmed,
        )
    ) {
        return { key: 'errorNetwork', detail: trimmed, action: 'none' }
    }

    return { key: 'errorOther', detail: trimmed, action: 'none' }
}

function requestConfirmation(
    description: string,
    action: () => Promise<unknown>,
): Promise<boolean> {
    return new Promise((resolve) => {
        pendingConfirmation.value = { description, action, resolve }
    })
}

async function resolveConfirmation(approved: boolean) {
    const pending = pendingConfirmation.value
    if (!pending) return
    pendingConfirmation.value = null
    if (!approved) {
        pending.resolve(false)
        return
    }
    try {
        await pending.action()
    } finally {
        pending.resolve(true)
    }
}

watch(
    [() => entries.value.length, busy],
    async () => {
        await nextTick()
        const list = listRef.value
        if (!list) return
        list.scrollTo({ top: list.scrollHeight })
    },
    { flush: 'post' },
)

watch(input, async () => {
    await nextTick()
    resizeInput()
})

onMounted(() => {
    void loadAIModels()
    inputRef.value?.focus()
})

onUnmounted(() => {
    controller?.abort()
    if (copyTimer) clearTimeout(copyTimer)
})

function resizeInput() {
    const element = inputRef.value
    if (!element) return
    element.style.height = 'auto'
    element.style.height = `${Math.min(element.scrollHeight, 160)}px`
}

function onComposerKeydown(event: KeyboardEvent) {
    if (event.key === 'Enter' && !event.shiftKey && !event.isComposing) {
        event.preventDefault()
        void submit()
    }
}

function buildHistory() {
    return entries.value
        .filter((entry) => entry.role !== 'notice' && !entry.error && entry.content.trim())
        .map((entry) =>
            entry.role === 'user'
                ? { role: 'user', content: entry.content }
                : { role: 'assistant', content: entry.content },
        )
}

/** Replace one entry in place so a streaming turn keeps its position. */
function updateEntry(index: number, map: (entry: ChatEntry) => ChatEntry) {
    const next = [...entries.value]
    next[index] = map(next[index])
    entries.value = next
}

/** Settle operations left running when a turn ends early (abort, error, codex). */
function settleOperations(operations: Operation[] | undefined, status: Operation['status']) {
    return (operations ?? []).map((operation) =>
        operation.status === 'running' ? { ...operation, status } : operation,
    )
}

async function submit() {
    const text = input.value.trim()
    if (!text || busy.value) return
    input.value = ''
    void nextTick(resizeInput)
    // The assistant row exists from the start so its operation log can stream in.
    entries.value = [
        ...entries.value,
        { id: crypto.randomUUID(), role: 'user', content: text },
        { id: crypto.randomUUID(), role: 'assistant', content: '', operations: [], pending: true },
    ]
    const turnIndex = entries.value.length - 1
    busy.value = true
    status.value = 'thinking'
    const abortController = new AbortController()
    controller = abortController
    try {
        instances.value = await list().catch(() => [])
        const context = { locale: navigator.language, instances: instances.value }
        const reply = await runLauncherAgent({
            signal: abortController.signal,
            context,
            request: text,
            history: buildHistory(),
            providerId: selectedModel.value?.providerId,
            modelId: selectedModel.value?.modelId,
            onProgress: (event) => {
                if (event.event_type === 'tool') {
                    const id = String(event.data.id ?? '')
                    const name = String(event.data.name ?? event.data.tool ?? '')
                    if (!name) return
                    const args = (event.data.args ?? {}) as Record<string, unknown>
                    const operation: Operation = {
                        id,
                        name,
                        label: operationLabel(name),
                        detail: operationDetail(name, args),
                        status: 'running',
                    }
                    updateEntry(turnIndex, (entry) => ({
                        ...entry,
                        operations: [...(entry.operations ?? []), operation],
                    }))
                    status.value = 'working'
                    return
                }
                if (event.event_type === 'tool_result') {
                    const id = String(event.data.id ?? '')
                    const result = event.data.result as { ok?: boolean; error?: string } | undefined
                    updateEntry(turnIndex, (entry) => ({
                        ...entry,
                        operations: (entry.operations ?? []).map((operation): Operation =>
                            operation.id === id
                                ? {
                                      ...operation,
                                      status: result && result.ok === false ? 'failed' : 'done',
                                      error: result?.error,
                                  }
                                : operation,
                        ),
                    }))
                    return
                }
                // Status moves thinking -> working once a tool starts and stays
                // there; resetting it here made the label flicker on every event.
            },
            confirm: requestConfirmation,
        })
        updateEntry(turnIndex, (entry) => ({
            ...entry,
            content: reply,
            pending: false,
            operations: settleOperations(entry.operations, 'done'),
        }))
    } catch (error) {
        if (error instanceof DOMException && error.name === 'AbortError') {
            updateEntry(turnIndex, (entry) => ({
                ...entry,
                pending: false,
                operations: settleOperations(entry.operations, 'failed'),
            }))
            entries.value = [
                ...entries.value,
                {
                    id: crypto.randomUUID(),
                    role: 'notice',
                    content: formatMessage(messages.stopped),
                },
            ]
        } else {
            const classified = classifyError(error)
            const providerLabel = classified.providerName ?? ''
            const body =
                classified.key === 'errorNoCredential' && providerLabel
                    ? formatMessage(messages[classified.key] as { defaultMessage: string }, {
                          provider: providerLabel,
                      })
                    : formatMessage(messages[classified.key] as { defaultMessage: string })
            updateEntry(turnIndex, (entry) => ({
                ...entry,
                pending: false,
                operations: settleOperations(entry.operations, 'failed'),
                error: true,
                content: body,
                errorKey: classified.key,
                errorDetail: classified.detail,
                errorProviderName: providerLabel,
                errorAction: classified.action,
            }))
        }
    } finally {
        busy.value = false
        status.value = 'idle'
        controller = null
        persistConversation()
        emit('conversation-change', conversationId.value)
        void nextTick(() => inputRef.value?.focus())
    }
}

function stop() {
    controller?.abort()
}

function useSuggestion(suggestion: Suggestion) {
    if (busy.value) return
    input.value = suggestion.prompt
    void submit()
}

/** Snapshot the live entries (without `pending`) into the local history store. */
function persistConversation() {
    const persisted = entries.value
        .filter((entry) => !entry.pending)
        .map((entry): ConversationEntry => ({
            role: entry.role,
            content: entry.content,
            operations: entry.operations,
            error: entry.error,
            errorKey: entry.errorKey,
            errorDetail: entry.errorDetail,
            errorProviderName: entry.errorProviderName,
            errorAction: entry.errorAction,
        }))
    if (!persisted.length) return
    const existing = getAIConversation(conversationId.value)
    upsertAIConversation({
        id: conversationId.value,
        title: conversationTitle(persisted),
        entries: persisted,
        model: selectedModel.value,
        createdAt: existing?.createdAt ?? Date.now(),
        updatedAt: Date.now(),
    })
}

function startNewChat() {
    if (busy.value) return
    entries.value = []
    input.value = ''
    pendingConfirmation.value = null
    conversationId.value = crypto.randomUUID()
    emit('conversation-change', conversationId.value)
    void nextTick(() => inputRef.value?.focus())
}

function openConversation(id: string) {
    if (busy.value) return
    const conversation = getAIConversation(id)
    if (!conversation) return
    conversationId.value = id
    selectedModel.value = conversation.model ?? null
    entries.value = conversation.entries.map((entry) => ({
        ...entry,
        id: crypto.randomUUID(),
    }))
    input.value = ''
    pendingConfirmation.value = null
    emit('conversation-change', conversationId.value)
    void nextTick(() => inputRef.value?.focus())
}

function deleteConversation(id: string) {
    removeAIConversation(id)
    if (id === conversationId.value) startNewChat()
}

async function copyEntry(id: string, content: string) {
    try {
        await navigator.clipboard.writeText(content)
        copiedId.value = id
        if (copyTimer) clearTimeout(copyTimer)
        copyTimer = setTimeout(() => {
            copiedId.value = null
        }, 1500)
    } catch {
        copiedId.value = null
    }
}

function renderMessage(content: string) {
    return renderHighlightedString(content)
}

defineExpose({ requestConfirmation, startNewChat, openConversation, deleteConversation })
</script>

<template>
    <div
        class="flex h-full min-h-0 w-full flex-col"
        role="region"
        :aria-label="formatMessage(messages.title)"
    >
        <header class="flex shrink-0 items-center gap-2.5 border-b border-surface-4 px-4 py-3">
            <span
                class="grid size-8 shrink-0 place-items-center rounded-lg bg-[var(--color-brand-highlight)] text-[var(--color-brand)]"
                aria-hidden="true"
            >
                <SparklesIcon class="size-4" />
            </span>
            <span
                class="min-w-0 flex-1 truncate text-sm font-semibold text-[var(--color-text-primary)]"
            >
                {{ formatMessage(messages.title) }}
            </span>
            <button
                v-tooltip="formatMessage(messages.newChat)"
                type="button"
                class="grid size-8 shrink-0 place-items-center rounded-lg border-0 bg-transparent text-[var(--color-text-tertiary)] transition hover:bg-surface-3 hover:text-[var(--color-text-primary)] focus-visible:outline-none focus-visible:ring-4 focus-visible:ring-brand-shadow disabled:opacity-40 disabled:hover:bg-transparent"
                :aria-label="formatMessage(messages.newChat)"
                :disabled="busy"
                @click="startNewChat"
            >
                <PlusIcon class="size-4" />
            </button>
            <button
                v-tooltip="formatMessage(messages.openSettings)"
                type="button"
                class="grid size-8 shrink-0 place-items-center rounded-lg border-0 bg-transparent text-[var(--color-text-tertiary)] transition hover:bg-surface-3 hover:text-[var(--color-text-primary)] focus-visible:outline-none focus-visible:ring-4 focus-visible:ring-brand-shadow"
                :aria-label="formatMessage(messages.openSettings)"
                @click="openAISettings"
            >
                <SettingsIcon class="size-4" />
            </button>
        </header>

        <div
            ref="listRef"
            class="min-h-0 flex-1 overflow-y-auto px-5"
            role="log"
            aria-live="polite"
        >
            <div
                v-if="!entries.length"
                class="mx-auto flex h-full w-full max-w-3xl flex-col items-center justify-center gap-6 px-6 text-center"
            >
                <span
                    class="grid size-12 place-items-center rounded-2xl bg-[var(--color-brand-highlight)] text-[var(--color-brand)]"
                    aria-hidden="true"
                >
                    <SparklesIcon class="size-6" />
                </span>
                <div class="space-y-1.5">
                    <h1 class="m-0 text-lg font-semibold text-[var(--color-text-primary)]">
                        {{ formatMessage(messages.greeting) }}
                    </h1>
                    <p class="m-0 text-sm text-[var(--color-text-tertiary)]">
                        {{ formatMessage(messages.editHint) }}
                    </p>
                </div>
                <Button v-if="!hasModels" type="base" size="sm" @click="openAISettings">
                    <SettingsIcon class="size-3.5" />
                    {{ formatMessage(messages.configurePrompt) }}
                </Button>
                <div class="flex flex-wrap justify-center gap-2">
                    <button
                        v-for="suggestion in suggestions"
                        :key="suggestion.label"
                        type="button"
                        class="flex items-center gap-1.5 rounded-full border border-surface-4 bg-surface-3 px-3 py-1.5 text-xs text-[var(--color-text-default)] transition-colors hover:border-brand hover:bg-surface-4 focus-visible:outline-none focus-visible:ring-4 focus-visible:ring-brand-shadow"
                        @click="useSuggestion(suggestion)"
                    >
                        <component
                            :is="suggestion.icon"
                            class="size-3.5 text-[var(--color-text-tertiary)]"
                        />
                        {{ suggestion.label }}
                    </button>
                </div>
            </div>

            <div v-else class="mx-auto flex w-full max-w-3xl flex-col gap-5 py-5">
                <template v-for="entry in entries" :key="entry.id">
                    <div v-if="entry.role === 'user'" class="ai-entry flex justify-end">
                        <p
                            class="m-0 max-w-[85%] whitespace-pre-wrap rounded-2xl rounded-tr-lg bg-surface-3 px-3.5 py-2 text-sm leading-relaxed text-[var(--color-text-primary)]"
                        >
                            {{ entry.content }}
                        </p>
                    </div>

                    <div v-else-if="entry.role === 'notice'" class="ai-entry flex justify-center">
                        <span class="text-xs text-[var(--color-text-tertiary)]">
                            {{ entry.content }}
                        </span>
                    </div>

                    <!-- Assistant turn: every launcher operation first, then the answer. -->
                    <div v-else class="ai-entry group flex flex-col gap-2">
                        <div class="flex min-h-7 items-center gap-2.5">
                            <span
                                class="grid size-7 shrink-0 place-items-center rounded-lg bg-[var(--color-brand-highlight)] text-[var(--color-brand)]"
                                aria-hidden="true"
                            >
                                <SparklesIcon class="size-3.5" />
                            </span>
                            <template
                                v-if="entry.pending && !entry.content && !entry.operations?.length"
                            >
                                <span class="ai-typing" aria-hidden="true">
                                    <span></span>
                                    <span></span>
                                    <span></span>
                                </span>
                                <span class="text-xs text-[var(--color-text-tertiary)]">
                                    {{ statusText }}
                                </span>
                            </template>
                            <span
                                v-else
                                class="text-xs font-semibold tracking-wide text-[var(--color-text-tertiary)]"
                            >
                                {{ formatMessage(messages.title) }}
                            </span>
                        </div>

                        <section
                            v-if="entry.operations?.length"
                            class="overflow-hidden rounded-xl border border-surface-4 bg-surface-2"
                            :aria-label="formatMessage(messages.operationsHeader)"
                        >
                            <header
                                class="flex items-center gap-2 border-b border-surface-4 px-3 py-2"
                            >
                                <WrenchIcon
                                    class="size-3.5 shrink-0 text-[var(--color-text-tertiary)]"
                                    aria-hidden="true"
                                />
                                <span
                                    class="text-xs font-semibold text-[var(--color-text-default)]"
                                    >{{ formatMessage(messages.operationsHeader) }}</span
                                >
                                <span
                                    class="ml-auto text-xs tabular-nums text-[var(--color-text-tertiary)]"
                                >
                                    {{ entry.operations.length }}
                                </span>
                            </header>
                            <ul class="m-0 flex list-none flex-col p-0">
                                <li
                                    v-for="operation in entry.operations"
                                    :key="operation.id"
                                    class="flex items-start gap-2.5 border-b border-surface-4 px-3 py-2 text-sm last:border-b-0"
                                >
                                    <span
                                        class="mt-0.5 grid size-4 shrink-0 place-items-center"
                                        aria-hidden="true"
                                    >
                                        <CheckIcon
                                            v-if="operation.status === 'done'"
                                            class="size-3.5 text-[var(--color-green)]"
                                        />
                                        <XIcon
                                            v-else-if="operation.status === 'failed'"
                                            class="size-3.5 text-[var(--color-red)]"
                                        />
                                        <SpinnerIcon
                                            v-else
                                            class="size-3.5 animate-spin text-[var(--color-brand)]"
                                        />
                                    </span>
                                    <span class="min-w-0 flex-1">
                                        <span class="text-[var(--color-text-default)]">{{
                                            operation.label
                                        }}</span>
                                        <span
                                            v-if="operation.detail"
                                            class="text-[var(--color-text-tertiary)]"
                                        >
                                            · {{ operation.detail }}
                                        </span>
                                        <span
                                            v-if="operation.error"
                                            class="block text-xs text-[var(--color-red)]"
                                        >
                                            {{ operation.error }}
                                        </span>
                                    </span>
                                </li>
                            </ul>
                        </section>

                        <div
                            v-if="entry.error"
                            class="rounded-xl border border-red bg-highlight-red p-3"
                        >
                            <div
                                class="flex items-center gap-1.5 text-xs font-medium text-[var(--color-red)]"
                            >
                                <CircleAlertIcon class="size-3.5 shrink-0" aria-hidden="true" />
                                {{ formatMessage(messages.error) }}
                            </div>
                            <p
                                class="m-0 mt-1 text-sm leading-relaxed text-[var(--color-text-default)]"
                            >
                                {{ entry.content }}
                            </p>
                            <button
                                v-if="entry.errorAction === 'settings'"
                                type="button"
                                class="mt-2 inline-flex items-center gap-1 rounded-md border border-current p-0.5 text-xs font-medium transition hover:opacity-80 focus-visible:outline-none focus-visible:ring-4 focus-visible:ring-brand-shadow"
                                @click="openAISettings"
                            >
                                <SettingsIcon class="size-3" aria-hidden="true" />
                                {{ formatMessage(messages.openSettingsCta) }}
                            </button>
                        </div>
                        <div
                            v-else-if="entry.content"
                            class="ai-markdown markdown-body text-sm leading-relaxed text-[var(--color-text-default)]"
                            v-html="renderMessage(entry.content)"
                        ></div>

                        <div v-if="entry.content && !entry.error" class="flex justify-end">
                            <button
                                v-tooltip="
                                    formatMessage(
                                        copiedId === entry.id ? messages.copied : messages.copy,
                                    )
                                "
                                type="button"
                                class="grid size-5 place-items-center rounded border-0 bg-transparent text-[var(--color-text-tertiary)] opacity-0 transition hover:text-[var(--color-text-primary)] focus-visible:opacity-100 focus-visible:outline-none group-hover:opacity-100"
                                :aria-label="
                                    formatMessage(
                                        copiedId === entry.id ? messages.copied : messages.copy,
                                    )
                                "
                                @click="copyEntry(entry.id, entry.content)"
                            >
                                <CheckIcon v-if="copiedId === entry.id" class="size-3.5" />
                                <CopyIcon v-else class="size-3.5" />
                            </button>
                        </div>
                    </div>
                </template>
            </div>
        </div>

        <footer class="shrink-0 border-t border-surface-4 bg-surface-1 px-5 pb-4 pt-3">
            <div class="mx-auto w-full max-w-3xl">
                <div
                    v-if="pendingConfirmation"
                    class="mb-3 rounded-[var(--radius-lg)] border border-orange bg-highlight-orange p-3"
                >
                    <div class="flex items-start gap-2.5">
                        <CircleAlertIcon
                            class="mt-0.5 size-4 shrink-0 text-[var(--color-orange)]"
                        />
                        <div class="min-w-0 flex-1">
                            <p class="m-0 text-xs text-[var(--color-text-tertiary)]">
                                {{ formatMessage(messages.confirmBody) }}
                            </p>
                            <p
                                class="m-0 mt-1 text-sm font-medium text-[var(--color-text-primary)]"
                            >
                                {{ pendingConfirmation.description }}
                            </p>
                        </div>
                    </div>
                    <div class="mt-3 flex justify-end gap-2">
                        <Button type="base" size="sm" @click="resolveConfirmation(false)">
                            {{ formatMessage(messages.confirmCancel) }}
                        </Button>
                        <Button
                            type="colored"
                            color="orange"
                            size="sm"
                            @click="resolveConfirmation(true)"
                        >
                            {{ formatMessage(messages.confirmRun) }}
                        </Button>
                    </div>
                </div>

                <form @submit.prevent="submit">
                    <div
                        class="overflow-hidden rounded-[var(--radius-xl)] border border-surface-4 bg-surface-3 transition focus-within:border-brand focus-within:ring-4 focus-within:ring-brand-shadow"
                    >
                        <textarea
                            ref="inputRef"
                            v-model="input"
                            rows="1"
                            class="block max-h-40 min-h-11 w-full resize-none border-0 bg-transparent px-3.5 pb-1 pt-3 text-sm text-[var(--color-text-primary)] placeholder:text-[var(--color-text-tertiary)] focus:outline-none disabled:opacity-60"
                            :placeholder="formatMessage(messages.placeholder)"
                            :aria-label="formatMessage(messages.placeholder)"
                            :disabled="busy"
                            @keydown="onComposerKeydown"
                        ></textarea>

                        <div class="flex items-center gap-2 px-2.5 pb-2.5">
                            <Combobox
                                v-model="selectedModelValue"
                                :options="[
                                    { value: '', label: formatMessage(messages.modelAuto) },
                                    ...modelOptions,
                                ]"
                                :disabled="!modelOptions.length"
                                width="custom"
                                class="w-40"
                                trigger-class="!min-h-0 !rounded-lg !px-2.5 !py-1.5 !text-xs"
                                dropdown-min-width="16rem"
                            >
                                <template #prefix>
                                    <SparklesIcon
                                        class="size-3.5 shrink-0 text-[var(--color-text-tertiary)]"
                                        aria-hidden="true"
                                    />
                                </template>
                                <template #selected>
                                    <span
                                        class="min-w-0 truncate text-xs font-medium text-[var(--color-text-default)]"
                                    >
                                        {{ modelShortLabel }}
                                    </span>
                                </template>
                            </Combobox>
                            <span class="min-w-0 flex-1" aria-hidden="true"></span>
                            <button
                                v-if="busy"
                                type="button"
                                class="grid size-8 shrink-0 place-items-center rounded-full border-0 bg-surface-4 text-[var(--color-text-primary)] transition hover:bg-surface-5 focus-visible:outline-none focus-visible:ring-4 focus-visible:ring-brand-shadow"
                                :aria-label="formatMessage(messages.stop)"
                                @click="stop"
                            >
                                <SquareIcon class="size-4" />
                            </button>
                            <button
                                v-else
                                type="submit"
                                class="grid size-8 shrink-0 place-items-center rounded-full border-0 bg-[var(--color-brand)] text-[var(--color-accent-contrast)] transition enabled:hover:brightness-110 disabled:opacity-40 focus-visible:outline-none focus-visible:ring-4 focus-visible:ring-brand-shadow"
                                :aria-label="formatMessage(messages.send)"
                                :disabled="!input.trim()"
                            >
                                <SendIcon class="size-4" />
                            </button>
                        </div>
                    </div>
                </form>
            </div>
        </footer>
    </div>
</template>

<style scoped>
.ai-entry {
    animation: ai-entry-in 260ms cubic-bezier(0.22, 1, 0.36, 1) both;
}

@keyframes ai-entry-in {
    from {
        opacity: 0;
        transform: translateY(0.375rem);
    }
    to {
        opacity: 1;
        transform: translateY(0);
    }
}

.ai-typing {
    display: inline-flex;
    align-items: center;
    gap: 3px;
}

.ai-typing span {
    width: 5px;
    height: 5px;
    border-radius: 9999px;
    background: var(--color-text-tertiary);
    animation: ai-typing-bounce 1.2s infinite ease-in-out;
}

.ai-typing span:nth-child(2) {
    animation-delay: 0.15s;
}

.ai-typing span:nth-child(3) {
    animation-delay: 0.3s;
}

@keyframes ai-typing-bounce {
    0%,
    80%,
    100% {
        opacity: 0.3;
        transform: translateY(0);
    }
    40% {
        opacity: 1;
        transform: translateY(-2px);
    }
}

.ai-markdown {
    overflow-wrap: anywhere;
}

.ai-markdown :deep(> :first-child) {
    margin-top: 0;
}

.ai-markdown :deep(> :last-child) {
    margin-bottom: 0;
}

.ai-markdown :deep(p) {
    margin: 0 0 0.6rem;
    line-height: 1.6;
}

.ai-markdown :deep(ul),
.ai-markdown :deep(ol) {
    margin: 0 0 0.6rem;
    padding-inline-start: 1.25rem;
}

.ai-markdown :deep(li) {
    line-height: 1.6;
}

.ai-markdown :deep(code) {
    padding: 0.1em 0.35em;
    border-radius: 0.35em;
    background: var(--surface-1);
    font-family: var(--font-mono, monospace);
    font-size: 0.9em;
}

.ai-markdown :deep(pre) {
    margin: 0 0 0.6rem;
    padding: 0.75rem;
    overflow-x: auto;
    border-radius: 0.5rem;
    background: var(--surface-1);
}

.ai-markdown :deep(pre code) {
    padding: 0;
    background: transparent;
}

.ai-markdown :deep(a) {
    color: var(--color-brand);
    text-decoration: underline;
}
</style>
