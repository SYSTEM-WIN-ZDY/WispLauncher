//! Remote announcement helpers.

export type RemoteAnnouncement = {
    id: string
    title: string
    summary: string | null
    content: string
    type: 'modal' | 'notification'
    priority: 'low' | 'normal' | 'high' | 'critical'
    starts_at: string
    ends_at: string | null
    published_at: string
    action_url: string | null
    action_label: string | null
}

/**
 * Shape accepted from remote payloads. `starts_at`, `summary`, `ends_at`,
 * `action_url` and `action_label` are optional; the rest are required.
 */
type RemoteAnnouncementInput = Omit<
    RemoteAnnouncement,
    'starts_at' | 'ends_at' | 'summary' | 'action_url' | 'action_label'
> & {
    starts_at?: string
    summary?: string
    ends_at?: string
    action_url?: string
    action_label?: string
}

export function safeAnnouncementUrl(value: unknown): string | null {
    if (typeof value !== 'string') return null
    try {
        const url = new URL(value)
        return ['https:', 'http:'].includes(url.protocol) && !url.username && !url.password
            ? url.href
            : null
    } catch {
        return null
    }
}

export function parseAnnouncements(value: unknown): RemoteAnnouncement[] | null {
    if (!Array.isArray(value) || value.length > 200) return null
    const items: RemoteAnnouncement[] = []
    const ids = new Set<string>()
    for (const entry of value) {
        if (!entry || typeof entry !== 'object') continue
        const item = entry as Partial<RemoteAnnouncementInput>
        if (
            typeof item.id !== 'string' ||
            item.id.length > 100 ||
            ids.has(item.id) ||
            typeof item.title !== 'string' ||
            !item.title.trim() ||
            item.title.length > 120 ||
            typeof item.content !== 'string' ||
            item.content.length > 20000 ||
            (item.summary != null &&
                (typeof item.summary !== 'string' || item.summary.length > 300)) ||
            !['modal', 'notification'].includes(String(item.type)) ||
            !['low', 'normal', 'high', 'critical'].includes(String(item.priority)) ||
            typeof item.published_at !== 'string' ||
            !Number.isFinite(Date.parse(item.published_at)) ||
            (item.starts_at != null &&
                (typeof item.starts_at !== 'string' || !Number.isFinite(Date.parse(item.starts_at)))) ||
            (item.ends_at != null &&
                (typeof item.ends_at !== 'string' || !Number.isFinite(Date.parse(item.ends_at)))) ||
            (item.action_label != null &&
                (typeof item.action_label !== 'string' || item.action_label.length > 80)) ||
            (item.action_url != null && !safeAnnouncementUrl(item.action_url))
        )
            continue
        ids.add(item.id)
        items.push({
            id: item.id,
            title: item.title,
            content: item.content,
            type: item.type ?? 'notification',
            priority: item.priority ?? 'normal',
            starts_at: item.starts_at ?? item.published_at,
            ends_at: item.ends_at ?? null,
            published_at: item.published_at,
            action_url: item.action_url ?? null,
            action_label: item.action_label ?? null,
            summary: item.summary ?? null,
        } as RemoteAnnouncement)
    }
    const rank = { low: 0, normal: 1, high: 2, critical: 3 }
    return items.sort(
        (first, second) =>
            rank[second.priority] - rank[first.priority] ||
            Date.parse(second.published_at) - Date.parse(first.published_at),
    )
}

export function isAnnouncementActive(item: RemoteAnnouncement, now = Date.now()) {
    return Date.parse(item.starts_at) <= now && (!item.ends_at || Date.parse(item.ends_at) > now)
}

export function announcementKey(item: RemoteAnnouncement) {
    return item.id + ':' + item.published_at
}

export const REMOTE_ANNOUNCEMENTS_UPDATED_EVENT = 'wisp:remote-announcements-updated'
export const OPEN_REMOTE_ANNOUNCEMENT_CENTER_EVENT = 'wisp:open-remote-announcement-center'
