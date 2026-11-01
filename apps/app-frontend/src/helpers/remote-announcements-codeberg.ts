import type { RemoteAnnouncement } from './remote-announcements.ts'

/**
 * Converts Codeberg API responses into the launcher's announcement shape.
 *
 * Two Codeberg sources are accepted:
 * - `/contents/<file>` returns `{ encoding: "base64", content: "<b64>" }`.
 *   The file body is itself a JSON document (either an array of announcement
 *   objects, or `{ announcements: [...] }`).
 * - `/releases` returns an array of release objects.
 *
 * Normalized into `RemoteAnnouncement[]` so the UI layer does not care which
 * endpoint produced the data.
 */

function decodeBase64(value: string): string {
    try {
        return atob(value)
    } catch {
        return ''
    }
}

type CodebergReleaseLike = {
    tag_name?: string
    name?: string
    body?: string | null
    published_at?: string
    created_at?: string
    id?: number
}

function asRecord(value: unknown): Record<string, unknown> | null {
    return value !== null && typeof value === 'object' ? (value as Record<string, unknown>) : null
}

/**
 * Decodes a base64-wrapped `/contents/` payload into a JSON value,
 * returning `null` when the payload is not a base64 content object.
 */
export function decodeCodebergContents(text: unknown): unknown | null {
    const obj = asRecord(text)
    if (!obj || obj.encoding !== 'base64' || typeof obj.content !== 'string') return null
    try {
        return JSON.parse(decodeBase64(obj.content))
    } catch {
        return null
    }
}

/**
 * Maps a single entry (an announcement object from a JSON file, or a Codeberg
 * release object) into a `RemoteAnnouncement`. Returns `null` when the entry
 * is not a valid announcement source.
 */
function toAnnouncement(entry: unknown): RemoteAnnouncement | null {
    const obj = asRecord(entry)
    if (!obj) return null

    // Announcement object (already in RemoteAnnouncement-ish shape).
    if (typeof obj.id === 'string' && typeof obj.title === 'string' && typeof obj.content === 'string') {
        const publishedAt =
            typeof obj.published_at === 'string' ? obj.published_at : new Date().toISOString()
        return {
            id: obj.id,
            title: obj.title.slice(0, 120),
            summary: typeof obj.summary === 'string' ? obj.summary : null,
            content: obj.content,
            type: obj.type === 'modal' ? 'modal' : 'notification',
            priority: (['low', 'normal', 'high', 'critical'].includes(obj.priority as string)
                ? obj.priority
                : 'normal') as RemoteAnnouncement['priority'],
            starts_at: typeof obj.starts_at === 'string' ? obj.starts_at : publishedAt,
            ends_at: typeof obj.ends_at === 'string' ? obj.ends_at : null,
            published_at: publishedAt,
            action_url: typeof obj.action_url === 'string' ? obj.action_url : null,
            action_label: typeof obj.action_label === 'string' ? obj.action_label : null,
        }
    }

    // Codeberg release object.
    const release = entry as CodebergReleaseLike
    const title = release.name ?? release.tag_name
    const body = release.body
    if (!title || !body) return null
    const publishedAt = release.published_at ?? release.created_at ?? new Date().toISOString()
    return {
        id: release.id !== undefined ? String(release.id) : `release-${release.tag_name ?? title}`,
        title: title.slice(0, 120),
        summary: null,
        content: body,
        type: 'notification',
        priority: 'normal',
        starts_at: publishedAt,
        ends_at: null,
        published_at: publishedAt,
        action_url: null,
        action_label: null,
    }
}

/**
 * Normalizes any accepted Codeberg payload shape into announcement items.
 *
 * Accepted input forms:
 * - a raw array of announcement/release objects
 * - a single announcement/release object
 * - an object with an `announcements` array
 */
export function codebergReleasesToAnnouncements(payload: unknown): RemoteAnnouncement[] {
    let entries: unknown[]
    if (Array.isArray(payload)) {
        entries = payload
    } else if (payload !== null && typeof payload === 'object') {
        const announcements = (payload as Record<string, unknown>).announcements
        entries = Array.isArray(announcements) ? announcements : [payload]
    } else {
        entries = []
    }

    const items: RemoteAnnouncement[] = []
    const seen = new Set<string>()
    for (const entry of entries) {
        const item = toAnnouncement(entry)
        if (item && !seen.has(item.id)) {
            seen.add(item.id)
            items.push(item)
        }
    }
    return items
}

/**
 * Returns items published within the last 30-day window when `includeAll`
 * is false, otherwise all items.
 *
 * The launcher only shows notifications from the last 30 days on first
 * fetch; all fetched notifications are kept afterwards and only disappear
 * when the user manually removes them.
 */
export function filterRecentAnnouncements(
    items: RemoteAnnouncement[],
    includeAll: boolean,
    now = Date.now(),
): RemoteAnnouncement[] {
    if (includeAll) return items
    const RECENT_WINDOW_MS = 30 * 24 * 60 * 60 * 1000
    const cutoff = now - RECENT_WINDOW_MS
    return items.filter((item) => Date.parse(item.published_at) >= cutoff)
}
