<script setup lang="ts">
import {
    Button,
    commonMessages,
    defineMessages,
    NewModal,
    useModalStack,
    useVIntl,
} from '@modrinth/ui'
import { renderString } from '@modrinth/utils'
import { fetch as tauriFetch } from '@tauri-apps/plugin-http'
import { openUrl } from '@tauri-apps/plugin-opener'
import { computed, nextTick, onMounted, onUnmounted, reactive, ref, watch } from 'vue'

import {
    announcementKey,
    isAnnouncementActive,
    OPEN_REMOTE_ANNOUNCEMENT_CENTER_EVENT,
    parseAnnouncements,
    REMOTE_ANNOUNCEMENTS_UPDATED_EVENT,
    type RemoteAnnouncement,
    safeAnnouncementUrl,
} from '@/helpers/remote-announcements'
import { filterRecentAnnouncements } from '@/helpers/remote-announcements-codeberg'

function decodeBase64Json(value: string): string {
    try {
        return atob(value)
    } catch {
        return ''
    }
}

const props = defineProps<{ ready: boolean; previewOnly?: boolean }>()
const { formatMessage } = useVIntl()
const { hasModal } = useModalStack()
const messages = defineMessages({
    view: { id: 'app.remote-announcements.view', defaultMessage: 'View announcement' },
    unread: { id: 'app.remote-announcements.unread', defaultMessage: 'Unread' },
    readAll: {
        id: 'app.remote-announcements.read-all',
        defaultMessage: 'Mark all announcements as read',
    },
    deleteItem: {
        id: 'app.remote-announcements.delete-item',
        defaultMessage: 'Remove announcement',
    },
    deleteAll: {
        id: 'app.remote-announcements.delete-all',
        defaultMessage: 'Remove all announcements',
    },
    centerTitle: { id: 'app.remote-announcements.center-title', defaultMessage: 'Announcements' },
    empty: { id: 'app.remote-announcements.empty', defaultMessage: 'No announcements' },
    previewTitle: {
        id: 'app.remote-announcements.preview-title',
        defaultMessage: 'Announcement style preview',
    },
    previewSummary: {
        id: 'app.remote-announcements.preview-summary',
        defaultMessage:
            'This is a local preview. Select View announcement to preview the full Markdown content.',
    },
    previewContent: {
        id: 'app.remote-announcements.preview-content',
        defaultMessage:
            '## Announcement preview\n\nThis is **sample content**, not a published announcement.\n\n- Supports headings, lists, and links\n- Close buttons are always available\n\n> Previewing does not change real announcement read status.\n\n| Type | Display |\n| --- | --- |\n| Modal | Full Markdown content |\n| Popup | Summary, then full content |\n\n[Visit the website](https://axlmc.org)',
    },
    previewAction: {
        id: 'app.remote-announcements.preview-action',
        defaultMessage: 'Visit website',
    },
})
const modal = ref<InstanceType<typeof NewModal>>()
const selected = ref<RemoteAnnouncement | null>(null)
const active = ref(false)
const centerOpen = ref(false)
const startupNotice = ref<RemoteAnnouncement | null>(null)
const html = computed(() => renderString(selected.value?.content ?? ''))
const stateKey = 'wisp-remote-announcements-v2'
const read = reactive(new Set<string>())
const deleted = reactive(new Set<string>())
const queuedThisSession = new Set<string>()
const startupNotified = new Set<string>()
let items: RemoteAnnouncement[] = []
let pending: RemoteAnnouncement[] = []
let cacheKey = ''
const CODEBERG_ANNOUNCEMENTS_ENDPOINTS = [
    'https://codeberg.org/SYSTEM-WIN-ZDY/Wisp-informations/raw/branch/main/announcements.json',
    'https://codeberg.org/api/v1/repos/SYSTEM-WIN-ZDY/Wisp-informations/contents/announcements.json',
]
let cacheLoaded = false
let inFlight = false
let disposed = false
let controller: AbortController | undefined
let interval: ReturnType<typeof setInterval> | undefined
let advanceTimer: ReturnType<typeof setTimeout> | undefined

const deletedKey = stateKey + ':deleted'

function persist() {
    if (props.previewOnly) return
    try {
        localStorage.setItem(
            stateKey,
            JSON.stringify({
                read: [...read].slice(-1000),
            }),
        )
    } catch {
        // localStorage may be unavailable (private mode / quota)
    }
}
function loadDeleted() {
    try {
        const saved = JSON.parse(localStorage.getItem(deletedKey) ?? 'null')
        if (saved && Array.isArray(saved.deleted)) {
            for (const key of saved.deleted) if (typeof key === 'string') deleted.add(key)
        }
    } catch {
        // Ignore malformed local delete-state
    }
}
function persistDeleted() {
    if (props.previewOnly) return
    try {
        localStorage.setItem(deletedKey, JSON.stringify({ deleted: [...deleted].slice(-500) }))
    } catch {
        // localStorage may be unavailable (private mode / quota)
    }
}
function deleteAnnouncement(item: RemoteAnnouncement) {
    const key = announcementKey(item)
    deleted.add(key)
    pending = pending.filter((entry) => announcementKey(entry) !== key)
    if (selected.value && announcementKey(selected.value) === key) selected.value = null
    persistDeleted()
    emitState()
}
function deleteAllAnnouncements() {
    for (const item of items) deleted.add(announcementKey(item))
    pending = []
    if (selected.value) selected.value = null
    persistDeleted()
    emitState()
}
function emitState() {
    window.dispatchEvent(
        new CustomEvent(REMOTE_ANNOUNCEMENTS_UPDATED_EVENT, {
            detail: {
                items,
                unreadKeys: items
                    .filter((item) => !read.has(announcementKey(item)))
                    .map(announcementKey),
            },
        }),
    )
}
function openCenter(item?: RemoteAnnouncement) {
    if (!props.ready || disposed) return
    centerOpen.value = true
    if (item) {
        startupNotice.value = null
        selectAnnouncement(item)
    } else if (!selected.value && items.length) {
        selectAnnouncement(items[0])
    }
    void nextTick(() => modal.value?.show())
}
function handleOpenCenter() {
    if (props.previewOnly) return
    openCenter()
}
async function show(item: RemoteAnnouncement) {
    if (
        disposed ||
        !props.ready ||
        !isAnnouncementActive(item) ||
        (hasModal.value && !active.value && !centerOpen.value)
    )
        return
    centerOpen.value = true
    active.value = true
    selectAnnouncement(item)
    await nextTick()
    if (!disposed) modal.value?.show()
}
function selectAnnouncement(item: RemoteAnnouncement) {
    selected.value = item
    const key = announcementKey(item)
    read.add(key)
    pending = pending.filter((entry) => announcementKey(entry) !== key)
    persist()
    emitState()
}
function markAllRead() {
    for (const item of items) {
        read.add(announcementKey(item))
    }
    pending = []
    persist()
    emitState()
}
function advance() {
    if (disposed || !props.ready || hasModal.value || active.value) return
    const next = pending.shift()
    if (next) {
        void show(next)
        return
    }
    for (const item of items) {
        const key = announcementKey(item)
        if (
            item.type === 'notification' &&
            !startupNotified.has(key) &&
            !read.has(key) &&
            isAnnouncementActive(item)
        ) {
            startupNotice.value = item
            startupNotified.add(key)
            setTimeout(() => {
                if (startupNotice.value === item) {
                    startupNotice.value = null
                    advance()
                }
            }, 8000)
            break
        }
    }
}
function closed() {
    active.value = false
    centerOpen.value = false
    if (advanceTimer) clearTimeout(advanceTimer)
    advanceTimer = setTimeout(advance, 350)
}
function sync(next: RemoteAnnouncement[], fresh: boolean) {
    const includeAll = !fresh || localStorage.getItem(deletedKey + ':seen') !== null
    const effective = includeAll ? next : filterRecentAnnouncements(next, false)
    if (!props.previewOnly) localStorage.setItem(deletedKey + ':seen', '1')
    items = effective.filter(
        (item) => isAnnouncementActive(item) && !deleted.has(announcementKey(item)),
    )
    const keys = new Set(items.map(announcementKey))
    pending = pending.filter((item) => keys.has(announcementKey(item)))
    if (selected.value && !keys.has(announcementKey(selected.value))) selected.value = null
    emitState()
    if (fresh) {
        for (const item of items) {
            const key = announcementKey(item)
            if (
                item.type === 'modal' &&
                !queuedThisSession.has(key) &&
                (!read.has(key) || item.priority === 'critical')
            ) {
                queuedThisSession.add(key)
                pending.push(item)
            }
        }
        advance()
    }
}
function loadCache() {
    if (cacheLoaded || !cacheKey) return
    cacheLoaded = true
    try {
        const cached = JSON.parse(localStorage.getItem(cacheKey) ?? 'null')
        if (
            cached &&
            typeof cached.savedAt === 'number' &&
            Date.now() - cached.savedAt < 86400000
        ) {
            const parsed = parseAnnouncements(cached.items)
            if (parsed) sync(parsed, false)
        }
    } catch {
        // Ignore malformed or expired cache payloads
    }
}
async function refresh() {
    if (inFlight || disposed) return
    inFlight = true
    const abort = new AbortController()
    controller = abort
    const timeout = setTimeout(() => abort.abort(), 30000)
    try {
        cacheKey = stateKey + ':cache:' + CODEBERG_ANNOUNCEMENTS_ENDPOINTS[0]
        if (disposed || abort.signal.aborted) return
        loadCache()

        for (const target of CODEBERG_ANNOUNCEMENTS_ENDPOINTS.map((url) => new URL(url))) {
            if (disposed || abort.signal.aborted) return
            let response: Response
            try {
                response = await tauriFetch(target.href, {
                    signal: abort.signal,
                    credentials: 'omit',
                })
            } catch {
                continue
            }
            if (!response.ok) continue
            const text = await response.text()
            if (text.length > 4500000) continue
            let result: unknown
            try {
                result = JSON.parse(text)
            } catch {
                continue
            }

            // /contents/ endpoint wraps the file as base64: { encoding: 'base64', content }
            let announcements: unknown
            if (
                result &&
                typeof result === 'object' &&
                !Array.isArray(result) &&
                (result as Record<string, unknown>).encoding === 'base64'
            ) {
                const raw = (result as Record<string, unknown>).content
                if (typeof raw !== 'string') continue
                try {
                    const decoded = JSON.parse(decodeBase64Json(raw))
                    announcements = Array.isArray(decoded)
                        ? decoded
                        : (decoded as Record<string, unknown>).announcements
                } catch {
                    continue
                }
            } else {
                announcements = Array.isArray(result)
                    ? result
                    : (result as Record<string, unknown>).announcements
            }

            const parsed = parseAnnouncements(announcements)
            if (!parsed || !parsed.length) continue
            sync(parsed, true)
            try {
                localStorage.setItem(
                    cacheKey,
                    JSON.stringify({ savedAt: Date.now(), items: parsed, deleted: [...deleted] }),
                )
            } catch {
                // Ignore cache write failures
            }
            return
        }
    } catch {
        // Network/parse failures are non-fatal; next reconnect retries
    } finally {
        clearTimeout(timeout)
        inFlight = false
        controller = undefined
    }
}
async function openLink(value: unknown) {
    const url = safeAnnouncementUrl(value)
    if (!url) return
    try {
        await openUrl(url)
    } catch {
        // Opener may reject unknown schemes
    }
}
function contentClick(event: MouseEvent) {
    const link = event.target instanceof Element ? event.target.closest('a') : null
    if (!link) return
    event.preventDefault()
    event.stopPropagation()
    void openLink(link.getAttribute('href'))
}
function preview(type: RemoteAnnouncement['type'], withAction = false) {
    if (!props.previewOnly || !props.ready || hasModal.value || disposed) return
    const now = new Date().toISOString()
    const item: RemoteAnnouncement = {
        id: 'local-preview-' + type,
        title: formatMessage(messages.previewTitle),
        summary: formatMessage(messages.previewSummary),
        content: formatMessage(messages.previewContent),
        type,
        priority: 'normal',
        starts_at: now,
        ends_at: null,
        published_at: now,
        action_label: withAction ? formatMessage(messages.previewAction) : null,
        action_url: withAction ? 'https://axlmc.org' : null,
    }
    read.clear()
    queuedThisSession.clear()
    sync([item], true)
}
defineExpose({ preview })
onMounted(() => {
    if (props.previewOnly) return
    loadDeleted()
    try {
        const saved = JSON.parse(localStorage.getItem(stateKey) ?? 'null')
        if (saved && Array.isArray(saved.read))
            for (const key of saved.read) if (typeof key === 'string') read.add(key)
    } catch {
        // Ignore malformed local read-state
    }
    window.addEventListener(OPEN_REMOTE_ANNOUNCEMENT_CENTER_EVENT, handleOpenCenter)
    const start = () => {
        if (disposed) return
        void refresh()
        interval = setInterval(() => {
            refresh()
        }, 15000)
    }
    // Defer the startup request until after first paint.
    if (typeof requestIdleCallback === 'function') {
        requestIdleCallback(start, { timeout: 2000 })
    } else {
        setTimeout(start, 500)
    }
})
watch([() => props.ready, hasModal], () => {
    if (advanceTimer) clearTimeout(advanceTimer)
    advanceTimer = setTimeout(advance, 350)
})
onUnmounted(() => {
    disposed = true
    controller?.abort()
    if (interval) clearInterval(interval)
    if (advanceTimer) clearTimeout(advanceTimer)
    window.removeEventListener(OPEN_REMOTE_ANNOUNCEMENT_CENTER_EVENT, handleOpenCenter)
})
</script>

<template>
    <div
        v-if="startupNotice"
        class="fixed right-4 top-16 z-50 w-[22rem] max-w-[calc(100vw-2rem)] rounded-xl border border-surface-5 bg-surface-3 p-3 shadow-lg"
    >
        <button class="w-full text-left" @click="startupNotice && openCenter(startupNotice)">
            <div class="mb-1 text-xs font-semibold uppercase text-brand">
                {{ formatMessage(messages.unread) }}
            </div>
            <div class="font-semibold text-[var(--color-text-primary)]">
                {{ startupNotice.title }}
            </div>
            <div
                v-if="startupNotice.summary"
                class="mt-1 line-clamp-2 text-sm text-[var(--color-text-tertiary)]"
            >
                {{ startupNotice.summary }}
            </div>
        </button>
    </div>
    <NewModal
        ref="modal"
        :header="formatMessage(messages.centerTitle)"
        :on-hide="closed"
        max-width="80vw"
        width="80vw"
        max-content-height="calc(80vh - 8rem)"
        scrollable
    >
        <div class="flex h-[calc(80vh-8rem)] min-h-0 gap-3">
            <aside
                class="flex min-h-0 w-[32%] min-w-[14rem] flex-col border-r border-surface-5 pr-3"
            >
                <div class="mb-2 flex items-center justify-between gap-2">
                    <span class="font-semibold text-[var(--color-text-primary)]">{{
                        formatMessage(messages.centerTitle)
                    }}</span>
                    <div class="flex gap-1">
                        <Button
                            v-if="items.some((item) => !read.has(announcementKey(item)))"
                            @click="markAllRead"
                            >{{ formatMessage(messages.readAll) }}</Button
                        >
                        <Button
                            v-if="items.length"
                            type="base"
                            color="red"
                            @click="deleteAllAnnouncements"
                            >{{ formatMessage(messages.deleteAll) }}</Button
                        >
                    </div>
                </div>
                <div
                    v-if="!items.length"
                    class="py-8 text-center text-sm text-[var(--color-text-tertiary)]"
                >
                    {{ formatMessage(messages.empty) }}
                </div>
                <div v-else class="flex min-h-0 flex-col gap-1 overflow-auto">
                    <div
                        v-for="item in items"
                        :key="announcementKey(item)"
                        class="group flex cursor-pointer items-start gap-2 rounded-lg p-2 text-left hover:bg-surface-4"
                        :class="{
                            'bg-surface-4':
                                selected && announcementKey(selected) === announcementKey(item),
                        }"
                        @click="selectAnnouncement(item)"
                    >
                        <span
                            class="mt-1.5 size-2 shrink-0 rounded-full"
                            :class="read.has(announcementKey(item)) ? 'opacity-0' : 'bg-red'"
                        />
                        <span class="min-w-0 flex-1">
                            <span
                                class="block truncate font-medium text-[var(--color-text-primary)]"
                                >{{ item.title }}</span
                            >
                            <span
                                class="block line-clamp-2 text-xs text-[var(--color-text-tertiary)]"
                                >{{ item.summary || item.content }}</span
                            >
                        </span>
                        <button
                            class="shrink-0 text-xs text-[var(--color-text-tertiary)] hover:text-red focus-visible:outline-none"
                            :aria-label="formatMessage(messages.deleteItem)"
                            @click.stop="deleteAnnouncement(item)"
                        >
                            ×
                        </button>
                    </div>
                </div>
            </aside>
            <section v-if="selected" class="min-h-0 min-w-0 flex-1 overflow-auto px-1">
                <h2 class="mb-4 text-xl font-semibold text-[var(--color-text-primary)]">
                    {{ selected.title }}
                </h2>
                <div
                    class="markdown-body break-words"
                    @click="contentClick"
                    @auxclick="contentClick"
                    v-html="html"
                />
                <div class="mt-4 flex justify-end gap-2">
                    <Button type="base" color="red" @click="deleteAnnouncement(selected)">
                        {{ formatMessage(messages.deleteItem) }}
                    </Button>
                    <Button
                        v-if="selected.action_url && selected.action_label"
                        type="colored"
                        color="brand"
                        @click="openLink(selected.action_url)"
                        >{{ selected.action_label }}</Button
                    >
                </div>
            </section>
            <div
                v-else
                class="flex flex-1 items-center justify-center text-sm text-[var(--color-text-tertiary)]"
            >
                {{ formatMessage(messages.empty) }}
            </div>
        </div>
        <template #actions>
            <div class="flex flex-wrap justify-end gap-2">
                <Button @click="modal?.hide()"
                    >{{ formatMessage(commonMessages.closeButton) }}
                </Button>
            </div>
        </template>
    </NewModal>
</template>
