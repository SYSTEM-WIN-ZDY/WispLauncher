<script setup lang="ts">
import {
    CheckIcon,
    CircleAlertIcon,
    CopyIcon,
    PackageIcon,
    PlusIcon,
    SendIcon,
    SettingsIcon,
    SparklesIcon,
    SquareIcon,
    WrenchIcon,
    XIcon,
} from '@modrinth/assets'
import { Button, commonMessages, defineMessages, useVIntl } from '@modrinth/ui'
import { renderHighlightedString } from '@modrinth/utils'
import { type Component, computed, nextTick, onMounted, onUnmounted, ref, watch } from 'vue'
import { useRouter } from 'vue-router'

import { type AIState, getAIState } from '@/helpers/ai'
import { list } from '@/helpers/instance'
import type { GameInstance } from '@/helpers/types'
import { runLauncherAgent } from '@/launcher-agent/run'

const props = withDefaults(
    defineProps<{
        open: boolean
        /** `page` renders the assistant as home content instead of a floating dialog. */
        variant?: 'overlay' | 'page'
        onClose?: () => void
    }>(),
    {
        open: false,
        variant: 'overlay',
        onClose: undefined,
    },
)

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
    newChat: {
        id: 'app.home.ai.new-chat',
        defaultMessage: 'New chat',
    },
    greeting: {
        id: 'app.home.ai.greeting',
        defaultMessage: 'What can I help you with?',
    },
    editHint: {
        id: 'app.home.ai.edit-hint',
        defaultMessage: 'Create instances, install mods, manage accounts and fix launch errors.',
    },
    hint: {
        id: 'app.home.ai.hint',
        defaultMessage: 'Enter to send',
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
    suggestionMods: {
        id: 'app.home.ai.suggestion.mods',
        defaultMessage: 'Install mods',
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
})

interface PendingConfirmation {
    description: string
    action: () => Promise<unknown>
    resolve: (approved: boolean) => void
}

interface ChatEntry {
    role: 'user' | 'assistant' | 'notice'
    content: string
    error?: boolean
    errorKey?: ErrorKindKey
    errorDetail?: string
    errorProviderName?: string
    errorAction?: 'settings' | 'none'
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
const copiedIndex = ref<number | null>(null)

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
        icon: PackageIcon,
        label: formatMessage(messages.suggestionMods),
        prompt: 'Help me install mods into one of my instances.',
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

const hasConversation = computed(() =>
    entries.value.some((entry) => entry.role === 'user' || entry.role === 'assistant'),
)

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
    () => props.open,
    (open) => {
        window.removeEventListener('keydown', handleKeydown)
        if (open && props.onClose) window.addEventListener('keydown', handleKeydown)
    },
    { immediate: true },
)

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
    if (props.variant === 'page') inputRef.value?.focus()
})

onUnmounted(() => {
    window.removeEventListener('keydown', handleKeydown)
    controller?.abort()
    if (copyTimer) clearTimeout(copyTimer)
})

function handleKeydown(event: KeyboardEvent) {
    if (event.key === 'Escape') props.onClose?.()
}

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
        .filter((entry) => entry.role !== 'notice' && !entry.error)
        .map((entry) =>
            entry.role === 'user'
                ? { role: 'user', content: entry.content }
                : { role: 'assistant', content: entry.content },
        )
}

async function submit() {
    const text = input.value.trim()
    if (!text || busy.value) return
    input.value = ''
    void nextTick(resizeInput)
    entries.value = [...entries.value, { role: 'user', content: text }]
    busy.value = true
    status.value = 'thinking'
    const abortController = new AbortController()
    controller = abortController
    try {
        const instances: GameInstance[] = await list().catch(() => [])
        const context = { locale: navigator.language, instances }
        const reply = await runLauncherAgent({
            signal: abortController.signal,
            context,
            request: text,
            history: buildHistory(),
            onProgress: (event) => {
                status.value = event.event_type === 'tool' ? 'working' : 'thinking'
            },
            confirm: requestConfirmation,
        })
        entries.value = [...entries.value, { role: 'assistant', content: reply }]
    } catch (error) {
        if (error instanceof DOMException && error.name === 'AbortError') {
            entries.value = [
                ...entries.value,
                { role: 'notice', content: formatMessage(messages.stopped) },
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
            entries.value = [
                ...entries.value,
                {
                    role: 'assistant',
                    error: true,
                    content: body,
                    errorKey: classified.key,
                    errorDetail: classified.detail,
                    errorProviderName: providerLabel,
                    errorAction: classified.action,
                },
            ]
        }
    } finally {
        busy.value = false
        status.value = 'idle'
        controller = null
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

function startNewChat() {
    if (busy.value) return
    entries.value = []
    input.value = ''
    pendingConfirmation.value = null
    void nextTick(() => inputRef.value?.focus())
}

async function copyEntry(index: number, content: string) {
    try {
        await navigator.clipboard.writeText(content)
        copiedIndex.value = index
        if (copyTimer) clearTimeout(copyTimer)
        copyTimer = setTimeout(() => {
            copiedIndex.value = null
        }, 1500)
    } catch {
        copiedIndex.value = null
    }
}

function renderMessage(content: string) {
    return renderHighlightedString(content)
}

defineExpose({ requestConfirmation })
</script>

<template>
    <div
        v-if="open"
        class="flex min-h-0 flex-col"
        :class="
            variant === 'page'
                ? 'h-[calc(100vh-7.5rem)] min-h-[24rem] w-full'
                : 'fixed left-1/2 top-1/2 z-[60] h-[min(36rem,80vh)] w-[min(40rem,calc(100vw-3rem))] -translate-x-1/2 -translate-y-1/2 overflow-hidden rounded-[var(--radius-xl)] border border-surface-4 bg-surface-2 shadow-lg'
        "
        :role="variant === 'page' ? 'region' : 'dialog'"
        :aria-modal="variant === 'page' ? undefined : 'true'"
        :aria-label="formatMessage(messages.title)"
    >
        <header class="flex shrink-0 items-center gap-2.5 border-b border-surface-4 px-5 py-3">
            <span
                class="grid size-7 shrink-0 place-items-center rounded-lg bg-surface-3 text-[var(--color-brand)]"
            >
                <SparklesIcon class="size-3.5" />
            </span>
            <span class="text-sm font-semibold text-[var(--color-text-primary)]">
                {{ formatMessage(messages.title) }}
            </span>
            <div class="ml-auto flex items-center gap-1">
                <button
                    v-tooltip="formatMessage(messages.openSettings)"
                    type="button"
                    class="grid size-7 place-items-center rounded-md border-0 bg-transparent text-[var(--color-text-tertiary)] transition hover:bg-surface-4 hover:text-[var(--color-text-primary)] focus-visible:outline-none focus-visible:ring-4 focus-visible:ring-brand-shadow"
                    :aria-label="formatMessage(messages.openSettings)"
                    @click="openAISettings"
                >
                    <SettingsIcon class="size-3.5" />
                </button>
                <button
                    v-if="hasConversation"
                    v-tooltip="formatMessage(messages.newChat)"
                    type="button"
                    class="grid size-7 shrink-0 place-items-center rounded-md border-0 bg-transparent text-[var(--color-text-tertiary)] transition hover:bg-surface-4 hover:text-[var(--color-text-primary)] disabled:opacity-40 focus-visible:outline-none focus-visible:ring-4 focus-visible:ring-brand-shadow"
                    :aria-label="formatMessage(messages.newChat)"
                    :disabled="busy"
                    @click="startNewChat"
                >
                    <PlusIcon class="size-3.5" />
                </button>
                <button
                    v-if="onClose"
                    type="button"
                    class="grid size-7 place-items-center rounded-md border-0 bg-transparent text-[var(--color-text-tertiary)] transition hover:bg-surface-4 hover:text-[var(--color-text-primary)] focus-visible:outline-none focus-visible:ring-4 focus-visible:ring-brand-shadow"
                    :aria-label="formatMessage(commonMessages.closeButton)"
                    @click="onClose"
                >
                    <XIcon class="size-3.5" />
                </button>
            </div>
        </header>

        <div
            ref="listRef"
            class="min-h-0 flex-1 overflow-y-auto px-5"
            role="log"
            aria-live="polite"
        >
            <div
                v-if="!entries.length"
                class="flex h-full flex-col items-center justify-center gap-6 px-6 text-center"
            >
                <div class="space-y-1.5">
                    <h1 class="m-0 text-lg font-semibold text-[var(--color-text-primary)]">
                        {{ formatMessage(messages.greeting) }}
                    </h1>
                    <p class="m-0 text-sm text-[var(--color-text-tertiary)]">
                        {{ formatMessage(messages.editHint) }}
                    </p>
                </div>
                <p v-if="!hasModels" class="m-0 text-xs text-[var(--color-orange)]">
                    {{ formatMessage(messages.configurePrompt) }}
                </p>
                <div class="flex flex-wrap justify-center gap-2">
                    <button
                        v-for="suggestion in suggestions"
                        :key="suggestion.label"
                        type="button"
                        class="flex items-center gap-1.5 rounded-full border border-surface-4 bg-surface-3 px-3 py-1.5 text-xs text-[var(--color-text-default)] transition hover:border-surface-5 focus-visible:outline-none focus-visible:ring-4 focus-visible:ring-brand-shadow"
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

            <div v-else class="mx-auto flex w-full max-w-2xl flex-col gap-5 py-5">
                <template v-for="(entry, index) in entries" :key="index">
                    <div v-if="entry.role === 'user'" class="flex justify-end">
                        <div
                            class="max-w-[85%] whitespace-pre-wrap rounded-xl rounded-br-sm bg-[var(--color-brand)] px-3.5 py-2 text-sm leading-relaxed text-[var(--color-accent-contrast)]"
                        >
                            {{ entry.content }}
                        </div>
                    </div>

                    <div v-else-if="entry.role === 'notice'" class="flex justify-center">
                        <span class="text-xs text-[var(--color-text-tertiary)]">
                            {{ entry.content }}
                        </span>
                    </div>

                    <div v-else class="group">
                        <div
                            v-if="entry.error"
                            class="mb-1.5 flex items-center gap-1.5 text-xs text-[var(--color-red)]"
                        >
                            <CircleAlertIcon class="size-3.5" />
                            {{ formatMessage(messages.error) }}
                        </div>
                        <div
                            class="ai-markdown markdown-body rounded-xl rounded-tl-sm border px-3.5 py-2.5 text-sm leading-relaxed"
                            :class="
                                entry.error
                                    ? 'border-red bg-red-highlight text-[var(--color-red)]'
                                    : 'border-surface-4 bg-surface-3 text-[var(--color-text-default)]'
                            "
                        >
                            <template v-if="entry.error">
                                <p class="m-0">{{ entry.content }}</p>
                                <button
                                    v-if="entry.errorAction === 'settings'"
                                    type="button"
                                    class="mt-2 inline-flex items-center gap-1 rounded-md border border-current px-2 py-1 text-xs font-medium transition hover:opacity-80 focus-visible:outline-none focus-visible:ring-4 focus-visible:ring-brand-shadow"
                                    @click="openAISettings"
                                >
                                    <SettingsIcon class="size-3" />
                                    {{ formatMessage(messages.openSettingsCta) }}
                                </button>
                            </template>
                            <div v-else v-html="renderMessage(entry.content)"></div>
                        </div>
                        <div class="mt-1 flex justify-end">
                            <button
                                v-if="!entry.error"
                                v-tooltip="
                                    formatMessage(
                                        copiedIndex === index ? messages.copied : messages.copy,
                                    )
                                "
                                type="button"
                                class="grid size-5 place-items-center rounded border-0 bg-transparent text-[var(--color-text-tertiary)] opacity-0 transition hover:text-[var(--color-text-primary)] focus-visible:opacity-100 focus-visible:outline-none group-hover:opacity-100"
                                :aria-label="
                                    formatMessage(
                                        copiedIndex === index ? messages.copied : messages.copy,
                                    )
                                "
                                @click="copyEntry(index, entry.content)"
                            >
                                <CheckIcon v-if="copiedIndex === index" class="size-3.5" />
                                <CopyIcon v-else class="size-3.5" />
                            </button>
                        </div>
                    </div>
                </template>

                <div
                    v-if="busy"
                    class="flex items-center gap-2 text-sm text-[var(--color-text-tertiary)]"
                >
                    <span class="ai-typing" aria-hidden="true">
                        <span></span>
                        <span></span>
                        <span></span>
                    </span>
                    {{ statusText }}
                </div>
            </div>
        </div>

        <footer class="shrink-0 px-5 py-3.5">
            <div
                v-if="pendingConfirmation"
                class="mb-3 rounded-[var(--radius-lg)] border border-orange bg-orange-highlight p-3"
            >
                <div class="flex items-start gap-2.5">
                    <CircleAlertIcon class="mt-0.5 size-4 shrink-0 text-[var(--color-orange)]" />
                    <div class="min-w-0 flex-1">
                        <p class="m-0 text-xs text-[var(--color-text-tertiary)]">
                            {{ formatMessage(messages.confirmBody) }}
                        </p>
                        <p class="m-0 mt-1 text-sm font-medium text-[var(--color-text-primary)]">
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

            <form class="mx-auto flex max-w-2xl items-center gap-2" @submit.prevent="submit">
                <div
                    class="flex min-h-10 flex-1 items-center rounded-[var(--radius-lg)] border border-surface-4 bg-surface-3 px-3 transition focus-within:border-brand focus-within:ring-4 focus-within:ring-brand-shadow"
                >
                    <textarea
                        ref="inputRef"
                        v-model="input"
                        rows="1"
                        class="max-h-32 min-h-10 flex-1 resize-none border-0 bg-transparent py-2 text-sm text-[var(--color-text-primary)] placeholder:text-[var(--color-text-tertiary)] focus:outline-none disabled:opacity-60"
                        :placeholder="formatMessage(messages.placeholder)"
                        :aria-label="formatMessage(messages.placeholder)"
                        :disabled="busy"
                        @keydown="onComposerKeydown"
                    ></textarea>
                </div>
                <button
                    v-if="busy"
                    type="button"
                    class="grid size-10 shrink-0 place-items-center rounded-full border-0 bg-surface-4 text-[var(--color-text-primary)] transition hover:bg-surface-5 focus-visible:outline-none focus-visible:ring-4 focus-visible:ring-brand-shadow"
                    :aria-label="formatMessage(messages.stop)"
                    @click="stop"
                >
                    <SquareIcon class="size-4" />
                </button>
                <button
                    v-else
                    type="submit"
                    class="grid size-10 shrink-0 place-items-center rounded-full border-0 bg-[var(--color-brand)] text-[var(--color-accent-contrast)] transition enabled:hover:brightness-110 disabled:opacity-40 focus-visible:outline-none focus-visible:ring-4 focus-visible:ring-brand-shadow"
                    :aria-label="formatMessage(messages.send)"
                    :disabled="!input.trim()"
                >
                    <SendIcon class="size-4" />
                </button>
            </form>
            <p
                v-if="!busy"
                class="mx-auto mt-1.5 max-w-2xl text-center text-[11px] text-[var(--color-text-tertiary)]"
            >
                {{ formatMessage(messages.hint) }}
            </p>
        </footer>
    </div>
</template>

<style scoped>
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
