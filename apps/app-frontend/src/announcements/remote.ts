import { fetch as tauriFetch } from '@tauri-apps/plugin-http'

import type { LauncherAnnouncement, LocalizedAnnouncementText } from './catalog'

/**
 * Live launcher version history pulled from the Codeberg `Wisp` repository.
 *
 * Tags in the repo are released launcher versions (e.g. `v1.0.3`) whose
 * tag message carries a changelog. Fetching tags here keeps the bundled
 * announcement catalog from silently going stale once a new version ships.
 *
 * Fetched tags are merged into `getAnnouncements()` (see catalog.ts) but
 * never replace bundled entries, and only tags whose version is at most
 * the running launcher version are returned, so the user only sees history
 * up to the version they are actually using.
 */

const CODEBERG_WISP_TAGS_API =
    'https://codeberg.org/api/v1/repos/SYSTEM-WIN-ZDY/Wisp/tags'

const REMOTE_ANNOUNCEMENTS_STORAGE_KEY = 'wisp-remote-version-announcements-v1'
const REMOTE_ANNOUNCEMENTS_MAX_AGE_MS = 24 * 60 * 60 * 1000

type RemoteTag = {
    name: string
    message?: string | null
    target?: string | null
    commit?: {
        when?: string
    } | null
}

let remoteAnnouncementsPromise: Promise<LauncherAnnouncement[]> | null = null

/**
 * Compares two launcher version strings (e.g. `1.10.1-beta.1`, `1.0.3`).
 *
 * The launcher version scheme is a fixed-width major.minor.patch prefix
 * followed by an optional `-pre.1`-style prerelease suffix. This is not a
 * general semver implementation: it only needs to order the versions that
 * appear in the bundled catalog and Codeberg tags, and a simple numeric
 * compare per `.`-segment with prerelease ranks lower than release is
 * enough and avoids pulling a dependency into the announcement catalog.
 */
export function compareLauncherVersions(a: string, b: string): number {
    const parse = (value: string): { numbers: number[]; prerelease: boolean } => {
        const [base, prerelease] = value.replace(/^v/i, '').split('-', 2)
        const numbers = base.split('.').map((part) => {
            const parsed = Number.parseInt(part, 10)
            return Number.isNaN(parsed) ? 0 : parsed
        })
        return { numbers, prerelease: prerelease !== undefined && prerelease.length > 0 }
    }
    const left = parse(a)
    const right = parse(b)
    const length = Math.max(left.numbers.length, right.numbers.length)
    for (let index = 0; index < length; index += 1) {
        const leftNumber = left.numbers[index] ?? 0
        const rightNumber = right.numbers[index] ?? 0
        if (leftNumber !== rightNumber) return leftNumber - rightNumber
    }
    // Prerelease ranks lower than the corresponding release.
    if (left.prerelease !== right.prerelease) return left.prerelease ? -1 : 1
    return 0
}

function tagToAnnouncement(tag: RemoteTag): LauncherAnnouncement | null {
    const rawVersion = tag.name.replace(/^v/i, '')
    if (!rawVersion || !tag.message || !tag.message.trim()) return null
    const parts = rawVersion.split('.')
    if (parts.length < 3 || parts.slice(0, 3).some((part) => Number.parseInt(part, 10) <= 0)) {
        return null
    }
    const publishedAt = tag.commit?.when?.slice(0, 10) ?? ''
    const titleText = tag.message.trim().split('\n')[0].slice(0, 120)
    return {
        id: `codeberg-${rawVersion}`,
        version: rawVersion,
        publishedAt,
        title: {
            'en-US': titleText || `WispLauncher ${rawVersion}`,
            'zh-CN': titleText || `WispLauncher ${rawVersion}`,
        } as LocalizedAnnouncementText,
        changes: undefined,
        notes: {
            'en-US': tag.message.trim(),
            'zh-CN': tag.message.trim(),
        },
    }
}

export function isVersionNotNewer(candidate: string, currentVersion: string): boolean {
    return compareLauncherVersions(candidate, currentVersion) <= 0
}

export function getRemoteAnnouncements(): readonly LauncherAnnouncement[] {
    return remoteAnnouncements
}

let remoteAnnouncements: LauncherAnnouncement[] = loadCachedRemoteAnnouncements()

function loadCachedRemoteAnnouncements(): LauncherAnnouncement[] {
    try {
        const raw = localStorage.getItem(REMOTE_ANNOUNCEMENTS_STORAGE_KEY)
        if (!raw) return []
        const parsed = JSON.parse(raw) as { fetchedAt?: number; items?: unknown }
        if (!parsed || typeof parsed.fetchedAt !== 'number' || parsed.fetchedAt <= 0) return []
        if (Date.now() - parsed.fetchedAt > REMOTE_ANNOUNCEMENTS_MAX_AGE_MS) return []
        const items = Array.isArray(parsed.items) ? parsed.items : []
        const announcements = items
            .map((entry) =>
                typeof entry === 'object' && entry !== null
                    ? (entry as LauncherAnnouncement)
                    : null,
            )
            .filter((entry): entry is LauncherAnnouncement => {
                if (!entry) return false
                const required = ['id', 'version', 'publishedAt', 'title'] as const
                return required.every((key) => (entry as Record<string, unknown>)[key] !== undefined)
            })
        return announcements
    } catch {
        return []
    }
}

function persistRemoteAnnouncements(announcements: LauncherAnnouncement[]): void {
    try {
        localStorage.setItem(
            REMOTE_ANNOUNCEMENTS_STORAGE_KEY,
            JSON.stringify({ fetchedAt: Date.now(), items: announcements }),
        )
    } catch {
        // localStorage may be unavailable (private mode / quota)
    }
}

export async function refreshRemoteAnnouncements(): Promise<LauncherAnnouncement[]> {
    if (!remoteAnnouncementsPromise) {
        remoteAnnouncementsPromise = fetchRemoteAnnouncements().finally(() => {
            remoteAnnouncementsPromise = null
        })
    }
    return remoteAnnouncementsPromise
}

async function fetchRemoteAnnouncements(): Promise<LauncherAnnouncement[]> {
    try {
        const response = await tauriFetch(CODEBERG_WISP_TAGS_API, {
            signal: AbortSignal.timeout(10_000),
            credentials: 'omit',
        })
        if (!response.ok) return remoteAnnouncements
        const text = await response.text()
        if (text.length > 4_500_000) return remoteAnnouncements
        const tags: RemoteTag[] = JSON.parse(text)
        if (!Array.isArray(tags)) return remoteAnnouncements
        const announcements = tags
            .map(tagToAnnouncement)
            .filter((announcement): announcement is LauncherAnnouncement => announcement !== null)
        if (announcements.length === 0) return remoteAnnouncements
        remoteAnnouncements = announcements
        persistRemoteAnnouncements(announcements)
        return announcements
    } catch {
        // Network/parse failures are non-fatal; cached or empty history stays available
        return remoteAnnouncements
    }
}

export async function getAnnouncementsUpToVersion(
    currentVersion: string,
): Promise<LauncherAnnouncement[]> {
    const remote = await refreshRemoteAnnouncements()
    return filterAnnouncementsUpToVersion(remote, currentVersion)
}
