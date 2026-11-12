import { ref } from 'vue'

/**
 * Local conversation history for the launcher AI assistant.
 *
 * Conversations are stored in the webview's `localStorage` so they survive
 * restarts without touching the launcher backend; the list is capped so the
 * quota cannot be exhausted by heavy usage.
 */

/** One launcher tool call recorded on an assistant turn. */
export interface ConversationOperation {
    id: string
    name: string
    label: string
    detail?: string
    status: 'running' | 'done' | 'failed'
    error?: string
}

/** A single message row; matches the panel's live entry minus `pending`. */
export interface ConversationEntry {
    role: 'user' | 'assistant' | 'notice'
    content: string
    operations?: ConversationOperation[]
    error?: boolean
    errorKey?: 'errorNoProvider' | 'errorNoCredential' | 'errorNetwork' | 'errorOther'
    errorDetail?: string
    errorProviderName?: string
    errorAction?: 'settings' | 'none'
}

export interface AIConversation {
    id: string
    title: string
    entries: ConversationEntry[]
    /** Pinned model for the conversation, or null when the default was used. */
    model?: { providerId: string; modelId: string } | null
    createdAt: number
    updatedAt: number
}

const STORAGE_KEY = 'wisp.ai.conversations.v1'
const MAX_CONVERSATIONS = 50

function isConversationEntry(value: unknown): value is ConversationEntry {
    if (!value || typeof value !== 'object') return false
    const entry = value as Record<string, unknown>
    return (
        entry.role === 'user' ||
        entry.role === 'assistant' ||
        entry.role === 'notice' ||
        typeof entry.content === 'string'
    )
}

function isConversation(value: unknown): value is AIConversation {
    if (!value || typeof value !== 'object') return false
    const conversation = value as Record<string, unknown>
    return (
        typeof conversation.id === 'string' &&
        Array.isArray(conversation.entries) &&
        conversation.entries.every(isConversationEntry)
    )
}

function loadConversations(): AIConversation[] {
    try {
        const raw = localStorage.getItem(STORAGE_KEY)
        if (!raw) return []
        const parsed: unknown = JSON.parse(raw)
        if (!Array.isArray(parsed)) return []
        return parsed
            .filter(isConversation)
            .map((conversation) => ({
                ...conversation,
                title: typeof conversation.title === 'string' ? conversation.title : '',
                createdAt: typeof conversation.createdAt === 'number' ? conversation.createdAt : 0,
                updatedAt: typeof conversation.updatedAt === 'number' ? conversation.updatedAt : 0,
            }))
            .sort((a, b) => b.updatedAt - a.updatedAt)
    } catch {
        return []
    }
}

/** Shared reactive list, newest first; every mutation persists immediately. */
export const aiConversations = ref<AIConversation[]>(loadConversations())

function persist() {
    try {
        localStorage.setItem(STORAGE_KEY, JSON.stringify(aiConversations.value))
    } catch {
        // Storage unavailable or over quota: keep the in-memory list usable.
    }
}

export function upsertAIConversation(conversation: AIConversation) {
    const list = aiConversations.value.filter((entry) => entry.id !== conversation.id)
    list.unshift(conversation)
    while (list.length > MAX_CONVERSATIONS) list.pop()
    aiConversations.value = list.sort((a, b) => b.updatedAt - a.updatedAt)
    persist()
}

export function removeAIConversation(id: string) {
    aiConversations.value = aiConversations.value.filter((entry) => entry.id !== id)
    persist()
}

export function getAIConversation(id: string): AIConversation | null {
    return aiConversations.value.find((entry) => entry.id === id) ?? null
}

/** Short title from the first user message, so history rows stay scannable. */
export function conversationTitle(
    entries: readonly Pick<ConversationEntry, 'role' | 'content'>[],
): string {
    const first = entries.find((entry) => entry.role === 'user' && entry.content.trim())
    const text = first?.content.trim().replace(/\s+/g, ' ') ?? ''
    if (!text) return ''
    return text.length > 40 ? `${text.slice(0, 40)}…` : text
}

/** Compact relative time for history rows, e.g. "just now", "3 hours ago". */
export function formatConversationTime(timestamp: number, locale: string = navigator.language) {
    const distance = Math.max(0, Date.now() - timestamp)
    const minutes = Math.round(distance / 60_000)
    const relative = new Intl.RelativeTimeFormat(locale, { numeric: 'always' })
    // Sub-minute ages would read as "in 0 minutes", so show the clock time.
    if (minutes < 1) {
        return new Intl.DateTimeFormat(locale, { hour: '2-digit', minute: '2-digit' }).format(
            timestamp,
        )
    }
    if (minutes < 60) return relative.format(-minutes, 'minute')
    const hours = Math.round(minutes / 60)
    if (hours < 24) return relative.format(-hours, 'hour')
    const days = Math.round(hours / 24)
    if (days < 7) return relative.format(-days, 'day')
    return new Date(timestamp).toLocaleDateString(locale)
}
