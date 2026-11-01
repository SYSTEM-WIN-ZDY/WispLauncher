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
import type { GameInstance } from '@/helpers/types'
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
        const gameVersion = String(args.game_version ?? '').trim()
        if (!name || !gameVersion) return fail('Missing name or game_version')
        const request = {
            name,
            gameVersion,
            loader: args.loader ? String(args.loader) : null,
            loaderVersion: args.loader_version ? String(args.loader_version) : null,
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
