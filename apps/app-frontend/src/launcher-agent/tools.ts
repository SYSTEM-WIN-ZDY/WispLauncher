import {
    add_offline_user,
    begin_device_login,
    browser_login,
    get_default_user,
    login,
    remove_user,
    set_default_user,
    users,
} from '@/helpers/auth'
import { install_create_instance } from '@/helpers/install'
import {
    apply_content_update_plan,
    list,
    plan_content_updates,
    update_repair_modrinth,
} from '@/helpers/instance'
import { get_game_versions, get_loader_versions } from '@/helpers/metadata.js'
import {
    emptyResourceTarget,
    resourceCheckUpdates,
    resourceGet,
    resourceListInstalled,
    resourceLocate,
    resourcePrepareOperation,
    resourceQueuePlan,
    type ResourceRef,
    resourceReleases,
    resourceSearch,
    type ResourceSelection,
    type ResourceTarget,
    type ResourceType,
    type SourceId,
    type SourceProjectMetadata,
} from '@/helpers/resources'
import type { GameInstance, InstanceLoader } from '@/helpers/types'
import { checkAppUpdate } from '@/helpers/utils.js'
/**
 * Launcher-side tool implementations backing the home AI assistant.
 *
 * Every tool routes through the launcher's own backend commands (the same
 * `invoke` calls the rest of the UI uses) rather than touching files or
 * shells directly, so the agent can never act outside what the launcher
 * already exposes. Tools marked `confirmation` in `tools.ts` additionally
 * require an explicit user approval step before `execute` is called.
 */

export interface LauncherAgentContext {
    locale: string
    instances: GameInstance[]
}

export interface LauncherAgentToolResult {
    ok: boolean
    data?: unknown
    error?: string
}

type ToolHandler = (
    args: Record<string, unknown>,
    ctx: LauncherAgentContext,
) => Promise<LauncherAgentToolResult>

const ok = (data?: unknown): LauncherAgentToolResult => ({ ok: true, data })
const fail = (error: string): LauncherAgentToolResult => ({ ok: false, error })

/**
 * Convert an arbitrary thrown value into a short, human-readable string. Some
 * rejections are structured objects rather than `Error`s, and `String(error)`
 * would render as `[object Object]` in the agent conversation.
 */
function formatToolError(error: unknown): string {
    if (typeof error === 'string') return error
    if (error instanceof Error) return error.message.trim() || error.name || 'Unknown error'
    if (error && typeof error === 'object') {
        const record = error as Record<string, unknown>
        const raw = record.message ?? record.error ?? record.reason
        if (typeof raw === 'string' && raw.trim()) return raw.trim()
        if (raw && typeof raw === 'object') {
            const nested = raw as Record<string, unknown>
            const nestedMsg = nested.message ?? nested.error ?? nested.reason
            if (typeof nestedMsg === 'string' && nestedMsg.trim()) return nestedMsg.trim()
            try {
                const serialized = JSON.stringify(raw)
                if (serialized && serialized !== '{}') return serialized
            } catch {
                /* fall through */
            }
        }
        try {
            const serialized = JSON.stringify(error)
            if (serialized && serialized !== '{}' && serialized !== 'undefined') {
                return serialized.length > 300 ? `${serialized.slice(0, 300)}…` : serialized
            }
        } catch {
            /* fall through */
        }
    }
    return 'Unknown error'
}

const RESOURCE_TYPE_IDS = [
    'mod',
    'plugin',
    'dataPack',
    'resourcePack',
    'shader',
    'modPack',
    'world',
] as const satisfies readonly ResourceType[]
const RESOURCE_SOURCE_IDS = [
    'modrinth',
    'curseforge',
    'mcarchive',
    'planet_minecraft',
] as const satisfies readonly SourceId[]

/** Clamp a numeric tool argument into [min, max], falling back to `fallback`. */
function clampInt(value: unknown, min: number, max: number, fallback: number): number {
    const parsed = typeof value === 'number' ? value : Number(value)
    if (!Number.isFinite(parsed)) return fallback
    return Math.min(Math.max(Math.trunc(parsed), min), max)
}

/** Keep only the array entries that are known ids, so invalid model output degrades gracefully. */
function pickKnown<T extends string>(value: unknown, known: readonly T[]): T[] {
    if (!Array.isArray(value)) return []
    const allowed = new Set<string>(known)
    return value.filter((entry): entry is T => typeof entry === 'string' && allowed.has(entry))
}

/**
 * Normalize the free-form `loader` argument into a valid launcher loader.
 * Unknown or missing values degrade to vanilla rather than failing the tool
 * call, since the install backend requires a concrete loader.
 */
function resolveLoader(value: unknown): InstanceLoader {
    const raw = String(value ?? '')
        .trim()
        .toLowerCase()
    const aliases: Record<string, InstanceLoader> = {
        '': 'vanilla',
        default: 'vanilla',
        none: 'vanilla',
        neo: 'neoforge',
        neo_forge: 'neoforge',
        neoforg: 'neoforge',
        opti_fine: 'optifine',
        'lite-loader': 'lite_loader',
        'lite loader': 'lite_loader',
    }
    if (raw in aliases) return aliases[raw]
    const known: readonly InstanceLoader[] = [
        'vanilla',
        'forge',
        'fabric',
        'quilt',
        'neoforge',
        'neobric',
        'optifine',
        'lite_loader',
        'cleanroom',
    ]
    return known.includes(raw as InstanceLoader) ? (raw as InstanceLoader) : 'vanilla'
}

/**
 * Resolve the `resource_id` / `source` + `project` tool arguments into a
 * canonical reference, its resource type and its project metadata.
 */
async function resolveResourceReference(args: Record<string, unknown>): Promise<
    | {
          reference: ResourceRef
          resourceType?: ResourceType
          projects: SourceProjectMetadata[]
      }
    | { error: string }
> {
    const source = pickKnown([args.source], RESOURCE_SOURCE_IDS)[0]
    const project = typeof args.project === 'string' ? args.project.trim() : ''
    const resourceId = typeof args.resource_id === 'string' ? args.resource_id.trim() : ''

    if (resourceId) {
        const resource = await resourceGet({ kind: 'resource', id: resourceId })
        return {
            reference: { kind: 'resource', id: resourceId },
            resourceType: resource.projects[0]?.types[0],
            projects: resource.projects,
        }
    }

    if (!source || !project)
        return {
            error: 'Provide either resource_id, or source plus project (from search_resources).',
        }
    const document = await resourceLocate(source, project)
    const meta = document.metadata
    return {
        reference: { kind: 'source', project: meta.project },
        resourceType: meta.types[0],
        projects: [meta],
    }
}

export const launcherAgentTools: Record<string, ToolHandler> = {
    // ── Read-only launcher state ──────────────────────────────

    list_instances: async (_args, ctx) =>
        ok(
            ctx.instances.map((instance) => ({
                id: instance.id,
                name: instance.name,
                gameVersion: instance.gameVersion,
                loaderId: instance.loaderId,
                loaderVersion: instance.loaderVersion,
            })),
        ),

    instance_detail: async (args) => {
        const instances = await list()
        const instance = instances.find((entry) => entry.id === String(args.instance_id))
        return instance ? ok(instance) : fail(`No instance with id ${String(args.instance_id)}`)
    },

    list_accounts: async () => {
        const accounts = await users(false)
        const defaultUser = await get_default_user(false).catch(() => null)
        return ok({
            accounts: accounts.map((account) => ({
                username: account.username ?? account.name,
                type: account.provider?.name ?? account.provider?.id,
            })),
            defaultUser,
        })
    },

    launcher_version: async () => {
        const { getVersion } = await import('@tauri-apps/api/app')
        return ok({ version: await getVersion() })
    },

    check_for_update: async () => {
        const update = await checkAppUpdate('release').catch(() => null)
        return ok({ update: update ?? 'up-to-date' })
    },

    // ── Minecraft versions, loaders and resources ─────────────
    // Read-only queries that answer "what is available right now" from the
    // launcher's live version manifests and the Modrinth/CurseForge backends.

    minecraft_versions: async (_args, ctx) => {
        const manifest = (await get_game_versions()) as {
            latest: { release: string }
            versions: { id: string; type: string; url: string }[]
        }
        const latestRelease = manifest.latest.release
        const releases = manifest.versions
            .filter((entry) => entry.type === 'release')
            .map((entry) => entry.id)
        const snapshots = manifest.versions
            .filter((entry) => entry.type === 'snapshot')
            .map((entry) => entry.id)
        const instancesBehindLatest = ctx.instances
            .filter(
                (instance) =>
                    instance.gameVersion &&
                    instance.gameVersion !== 'latest' &&
                    instance.gameVersion !== latestRelease &&
                    !snapshots.includes(instance.gameVersion),
            )
            .map((instance) => ({ name: instance.name, current: instance.gameVersion }))
        return ok({
            latest_release: latestRelease,
            recent_releases: releases.slice(0, 10),
            latest_snapshots: snapshots.slice(0, 5),
            instances_behind_latest: instancesBehindLatest,
        })
    },

    loader_versions: async (args) => {
        const loader = String(args.loader ?? '').trim()
        const gameVersion = String(args.game_version ?? '').trim()
        if (!loader || !gameVersion) return fail('Missing loader or game_version')
        const manifest = (await get_loader_versions(
            loader === 'neoforge' ? 'neo' : loader,
            gameVersion,
        )) as {
            gameVersions: Array<{ id: string; loaders: { id: string; stable: boolean }[] }>
        }
        const loaders =
            manifest.gameVersions.find((entry) => entry.id === gameVersion)?.loaders ?? []
        const limit = clampInt(args.limit, 1, 25, 10)
        return ok({
            loader,
            game_version: gameVersion,
            stable: loaders.find((entry) => entry.stable)?.id ?? null,
            versions: loaders.slice(0, limit).map((entry) => entry.id),
        })
    },

    search_resources: async (args) => {
        const text = String(args.query ?? '').trim()
        if (!text) return fail('Missing query')
        const types = pickKnown(args.types, RESOURCE_TYPE_IDS)
        const sources = pickKnown(args.sources, RESOURCE_SOURCE_IDS)
        const target: ResourceTarget = emptyResourceTarget()
        if (typeof args.game_version === 'string' && args.game_version)
            target.gameVersions = [args.game_version]
        if (typeof args.loader === 'string' && args.loader) target.loaders = [args.loader]
        if (typeof args.channel === 'string' && args.channel) target.channels = [args.channel]
        const page = await resourceSearch(
            {
                text,
                types,
                sources,
                target,
                categories: [],
                sort: 'downloads',
                pageSize: clampInt(args.limit, 1, 25, 8),
            },
            null,
        )
        const results = page.entries.map((entry) => {
            const ref = entry.defaultProject
            const meta =
                entry.projects.find(
                    (project) =>
                        project.project.source === ref.source &&
                        project.project.projectId === ref.projectId,
                ) ?? entry.projects[0]
            return {
                title: meta?.title ?? ref.projectId,
                source: ref.source,
                project_id: ref.projectId,
                resource_id: entry.resourceId,
                slug: meta?.slug ?? null,
                types: meta?.types ?? [],
                summary: meta?.summary ?? '',
                downloads: meta?.downloads ?? null,
                latest_published_at: meta?.latestPublishedAt ?? null,
            }
        })
        return ok({
            results,
            total: page.total.value ?? null,
            has_more: page.hasMore,
            source_failures: page.sourceFailures.map((failure) => failure.source),
        })
    },

    resource_info: async (args) => {
        const resource = await resolveResourceReference(args)
        if ('error' in resource) return fail(resource.error)
        const { reference, projects } = resource
        const target: ResourceTarget = emptyResourceTarget()
        if (typeof args.game_version === 'string' && args.game_version)
            target.gameVersions = [args.game_version]
        if (typeof args.loader === 'string' && args.loader) target.loaders = [args.loader]
        const releasesPage = await resourceReleases(reference, target, null)
        const limit = clampInt(args.limit, 1, 25, 5)
        return ok({
            projects: projects.map((project) => ({
                title: project.title,
                source: project.project.source,
                project_id: project.project.projectId,
                slug: project.slug,
                types: project.types,
                summary: project.summary,
                downloads: project.downloads,
                followers: project.followers,
                game_versions: project.gameVersions.slice(0, 10),
                loaders: project.loaders,
                latest_published_at: project.latestPublishedAt,
            })),
            releases: releasesPage.entries.slice(0, limit).map((release) => ({
                version: release.version,
                channel: release.channel,
                published_at: release.publishedAt,
                game_versions: release.compatibility.gameVersions,
                loaders: release.compatibility.loaders,
            })),
        })
    },

    list_instance_content: async (args) => {
        const instanceId = String(args.instance_id ?? '')
        if (!instanceId) return fail('Missing instance_id')
        const installed = await resourceListInstalled(instanceId)
        return ok({
            count: installed.length,
            items: installed.map((item) => ({
                entry_id: item.entryId,
                path: item.relativePath,
                type: item.resourceType,
                enabled: item.enabled,
                missing: item.missing,
                ownership: item.ownership.kind,
            })),
        })
    },

    check_content_updates: async (args) => {
        const instanceId = String(args.instance_id ?? '')
        if (!instanceId) return fail('Missing instance_id')
        const updates = await resourceCheckUpdates(instanceId)
        return ok({
            updates_available: Object.keys(updates.releases).length,
            updates: updates.releases,
            unresolved: updates.unresolved,
            failures: updates.failures,
            failed_entries: updates.failedEntries,
        })
    },

    install_resource: async (args) => {
        const instanceId = String(args.instance_id ?? '')
        if (!instanceId) return fail('Missing instance_id')
        const resource = await resolveResourceReference(args)
        if ('error' in resource) return fail(resource.error)
        const { reference, resourceType } = resource
        if (!resourceType) return fail('Could not determine the resource type of this resource')

        const target: ResourceTarget = emptyResourceTarget()
        if (typeof args.game_version === 'string' && args.game_version)
            target.gameVersions = [args.game_version]
        if (typeof args.loader === 'string' && args.loader) target.loaders = [args.loader]
        const releaseVersion = typeof args.release_version === 'string' ? args.release_version : ''

        let releases = (await resourceReleases(reference, target, null)).entries
        let selected = releaseVersion
            ? releases.find((entry) => entry.version === releaseVersion)
            : undefined
        if (releaseVersion && !selected) {
            // The compatibility target may filter the requested version out; retry without one.
            releases = (await resourceReleases(reference, emptyResourceTarget(), null)).entries
            selected = releases.find((entry) => entry.version === releaseVersion)
        }
        if (!selected) selected = releases[0]
        if (!selected) return fail('This resource has no available releases')

        const selection: ResourceSelection = {
            id: crypto.randomUUID(),
            resource: reference,
            release: { kind: 'release', reference: selected.reference },
            resourceType,
            scope: { kind: 'instance' },
        }
        const plan = await resourcePrepareOperation(instanceId, 'install', [selection], true)
        const blocking = plan.issues.filter((issue) => issue.blocking)
        if (blocking.length)
            return fail(
                `The install plan has blocking issues: ${blocking
                    .map((issue) => `${issue.code}: ${issue.message}`)
                    .join('; ')}`,
            )
        const job = await resourceQueuePlan(plan.id, plan.revision)
        return ok({
            job,
            release: { version: selected.version, channel: selected.channel },
            compatibility_warnings: plan.exceptions.map((entry) => entry.dimensions.join('+')),
            node_count: plan.nodes.length,
        })
    },

    // ── Account management ────────────────────────────────────

    create_offline_account: async (args) => {
        const username = String(args.username ?? '').trim()
        if (!username) return fail('Missing username')
        const uuid = typeof args.uuid === 'string' ? args.uuid : crypto.randomUUID()
        await add_offline_user(username, uuid)
        return ok({ username, uuid })
    },

    sign_in_microsoft: async () => {
        await browser_login()
        return ok({ result: 'browser sign-in opened; complete it in the browser window' })
    },

    sign_in_device: async () => {
        const device = await begin_device_login()
        return ok({ code: device.user_code, verificationUrl: device.verification_uri })
    },

    sign_in_mojang: async () => {
        await login(false)
        return ok({ result: 'Mojang sign-in flow started in the browser' })
    },

    set_default_account: async (args) => {
        const user = String(args.username ?? '').trim()
        if (!user) return fail('Missing username')
        await set_default_user(user)
        return ok({ defaultUser: user })
    },

    remove_account: async (args) => {
        const user = String(args.username ?? '').trim()
        if (!user) return fail('Missing username')
        await remove_user(user)
        return ok({ removed: user })
    },

    // ── Instance / mod installation ───────────────────────────

    create_instance: async (args) => {
        const name = String(args.name ?? '').trim()
        if (!name) return fail('Missing name')
        const loader = resolveLoader(args.loader)
        // Vanilla instances take no loader version; otherwise pass the model
        // value when given and let the backend pick the newest one when not.
        const loaderVersion =
            loader !== 'vanilla' ? String(args.loader_version ?? '').trim() || null : null
        let gameVersion = String(args.game_version ?? '').trim()
        // The schema advertises the "latest" alias, but the install backend
        // only accepts a concrete version id, so resolve it here.
        if (!gameVersion || /^latest$/i.test(gameVersion)) {
            const manifest = (await get_game_versions()) as {
                latest: { release: string }
            }
            gameVersion = manifest.latest.release
        }
        const request = {
            name,
            gameVersion,
            loader,
            loaderVersion,
            iconPath: null,
        }
        const snapshot = await install_create_instance(request)
        return ok(snapshot)
    },

    update_modrinth_instance: async (args) => {
        const instanceId = String(args.instance_id ?? '')
        if (!instanceId) return fail('Missing instance_id')
        const plan = await plan_content_updates(instanceId, 'user_added')
        if (!plan?.id) return ok({ updated: 0 })
        const snapshot = await apply_content_update_plan(plan.id)
        return ok(snapshot)
    },

    repair_instance: async (args) => {
        const instanceId = String(args.instance_id ?? '')
        if (!instanceId) return fail('Missing instance_id')
        const snapshot = await update_repair_modrinth(instanceId)
        return ok(snapshot)
    },

    // ── Maintenance ───────────────────────────────────────────

    update_launcher: async () => {
        const { downloadAvailableAppUpdate, installAvailableAppUpdate } =
            await import('@/providers/app-update')
        await downloadAvailableAppUpdate()
        await installAvailableAppUpdate()
        return ok({
            message: 'Launcher update triggered; the launcher will restart to finish installing.',
        })
    },
}

export function hasLauncherAgentTool(name: string): boolean {
    return Object.prototype.hasOwnProperty.call(launcherAgentTools, name)
}

export async function executeLauncherAgentTool(
    name: string,
    args: Record<string, unknown>,
    ctx: LauncherAgentContext,
): Promise<LauncherAgentToolResult> {
    const handler = launcherAgentTools[name]
    if (!handler) return fail(`Unknown launcher tool: ${name}`)
    try {
        return await handler(args, ctx)
    } catch (error) {
        return fail(formatToolError(error))
    }
}
