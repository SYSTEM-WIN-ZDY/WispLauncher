import { tool, type ToolDefinition as LangChainTool } from '@langchain/core/tools'
import { registerHarnessProfile } from 'deepagents/browser'
import { z } from 'zod'

import { executeLauncherAgentTool, type LauncherAgentContext, launcherAgentTools } from './tools.ts'

export { LauncherAgentModel } from './model.ts'

registerHarnessProfile('wisp-launcher-agent', {
    excludedTools: [
        'ls',
        'read_file',
        'write_file',
        'edit_file',
        'delete',
        'glob',
        'grep',
        'execute',
        'task',
        'write_todos',
    ],
    generalPurposeSubagent: { enabled: false },
})

export type ConfirmationUi = (
    description: string,
    action: () => Promise<unknown>,
) => Promise<boolean>

/**
 * Tools whose execution mutates launcher state or requires launching a
 * sub-flow. These are the ones gated behind an explicit user confirmation in
 * the UI before `execute` actually runs.
 */
const CONFIRMATION_TOOLS = new Set([
    'create_offline_account',
    'sign_in_microsoft',
    'sign_in_device',
    'sign_in_mojang',
    'set_default_account',
    'remove_account',
    'create_instance',
    'update_modrinth_instance',
    'install_resource',
    'repair_instance',
    'update_launcher',
])

export function isConfirmationTool(name: string): boolean {
    return CONFIRMATION_TOOLS.has(name)
}

interface ToolDescription {
    name: string
    description: string
    schema: z.ZodTypeAny
}

const TOOL_DESCRIPTIONS: ToolDescription[] = [
    {
        name: 'list_instances',
        description: 'List all launcher instances with id, name, game version and loader.',
        schema: z.object({}),
    },
    {
        name: 'instance_detail',
        description: 'Get the full details of one instance by its id.',
        schema: z.object({ instance_id: z.string() }),
    },
    {
        name: 'list_accounts',
        description: 'List the accounts available in the launcher and the current default account.',
        schema: z.object({}),
    },
    {
        name: 'launcher_version',
        description: 'Return the running launcher version.',
        schema: z.object({}),
    },
    {
        name: 'check_for_update',
        description: 'Check whether a newer release-channel launcher build is available.',
        schema: z.object({}),
    },
    {
        name: 'minecraft_versions',
        description:
            'Query the live Minecraft version manifest: the latest official release, the most recent releases and snapshots, and which of the user\'s instances are behind the latest release. Use it for any question about "the latest Minecraft version" or which versions are new.',
        schema: z.object({}),
    },
    {
        name: 'loader_versions',
        description:
            'Query the available mod-loader versions for one Minecraft version (Fabric, Forge, NeoForge or Quilt). Return the stable pick, the most recent releases and the version list. Use "neoforge" as the loader id.',
        schema: z.object({
            loader: z.enum(['fabric', 'forge', 'neoforge', 'quilt']),
            game_version: z.string().describe('A concrete Minecraft version id such as 1.21.4'),
            limit: z.number().int().min(1).max(25).optional(),
        }),
    },
    {
        name: 'search_resources',
        description:
            "Search the launcher's resource sources (Modrinth, CurseForge, ...) for mods, plugins, data packs, resource packs, shader packs, modpacks or worlds. Translate user terms to types: 模组=mod/plugin, 光影=shader, 资源包/材质包=resourcePack, 整合包=modPack, 数据包=dataPack. Each result carries source + project_id (or resource_id) for the resource_info and install_resource tools.",
        schema: z.object({
            query: z.string(),
            types: z
                .array(
                    z.enum([
                        'mod',
                        'plugin',
                        'dataPack',
                        'resourcePack',
                        'shader',
                        'modPack',
                        'world',
                    ]),
                )
                .optional(),
            sources: z
                .array(z.enum(['modrinth', 'curseforge', 'mcarchive', 'planet_minecraft']))
                .optional(),
            game_version: z.string().optional(),
            loader: z.string().optional(),
            channel: z.enum(['release', 'beta', 'alpha']).optional(),
            limit: z.number().int().min(1).max(25).optional(),
        }),
    },
    {
        name: 'resource_info',
        description:
            "Read one resource's full metadata (title, summary, downloads, supported game versions and loaders) and its most recent releases. Pass the resource_id, or source plus project_id, returned by search_resources.",
        schema: z.object({
            resource_id: z.string().optional(),
            source: z.enum(['modrinth', 'curseforge', 'mcarchive', 'planet_minecraft']).optional(),
            project: z
                .string()
                .optional()
                .describe(
                    'The project id (or slug) of the resource on the chosen source; required when resource_id is not given',
                ),
            game_version: z.string().optional(),
            loader: z.string().optional(),
            limit: z.number().int().min(1).max(25).optional(),
        }),
    },
    {
        name: 'list_instance_content',
        description:
            'List the content items installed in an instance (mods, shaders, resource packs, ...), with their types, paths and enabled state. Read-only.',
        schema: z.object({ instance_id: z.string() }),
    },
    {
        name: 'check_content_updates',
        description:
            'Check which of the content items installed in an instance have newer releases available. Read-only; to actually apply updates use update_modrinth_instance or install_resource.',
        schema: z.object({ instance_id: z.string() }),
    },
    {
        name: 'install_resource',
        description:
            'Install a resource (mod, shader pack, resource pack, data pack, ...) from Modrinth or CurseForge into an instance, with its dependencies. Requires user confirmation before running.',
        schema: z.object({
            instance_id: z.string(),
            source: z.enum(['modrinth', 'curseforge', 'mcarchive', 'planet_minecraft']).optional(),
            project: z.string().optional(),
            resource_id: z.string().optional(),
            release_version: z
                .string()
                .describe(
                    'A specific release version to install; omit to install the newest compatible one',
                ),
            game_version: z.string().optional(),
            loader: z.string().optional(),
        }),
    },
    {
        name: 'create_offline_account',
        description:
            'Create a new offline (username-only) account. Requires user confirmation before running.',
        schema: z.object({ username: z.string(), uuid: z.string().optional() }),
    },
    {
        name: 'sign_in_microsoft',
        description:
            'Start a Microsoft browser sign-in for a new account. Requires user confirmation before running.',
        schema: z.object({}),
    },
    {
        name: 'sign_in_device',
        description:
            'Start a Microsoft device-code sign-in and return the code plus verification URL. Requires user confirmation before running.',
        schema: z.object({}),
    },
    {
        name: 'sign_in_mojang',
        description:
            'Start a Mojang browser sign-in for a legacy account. Requires user confirmation before running.',
        schema: z.object({}),
    },
    {
        name: 'set_default_account',
        description:
            'Set the default account used for launches. Requires user confirmation before running.',
        schema: z.object({ username: z.string() }),
    },
    {
        name: 'remove_account',
        description:
            'Remove an account from the launcher. Requires user confirmation before running.',
        schema: z.object({ username: z.string() }),
    },
    {
        name: 'create_instance',
        description: 'Create a new Minecraft instance. Requires user confirmation before running.',
        schema: z.object({
            name: z.string(),
            game_version: z
                .string()
                .optional()
                .describe(
                    'A concrete Minecraft version id such as 1.21.4, or the alias "latest" for the newest official release. Omit to create the instance on the latest official release. Do not invent version ids.',
                ),
            loader: z
                .string()
                .optional()
                .describe(
                    'Loader id: vanilla, forge, fabric, quilt, neoforge, optifine, lite_loader or cleanroom. Omit for vanilla.',
                ),
            loader_version: z
                .string()
                .optional()
                .describe(
                    'Optional loader version. Omit to use the newest release for the chosen loader; pick one via loader_versions first. Ignored for vanilla.',
                ),
        }),
    },
    {
        name: 'update_modrinth_instance',
        description:
            'Update all user-added content in an instance to the latest available versions. Requires user confirmation before running.',
        schema: z.object({ instance_id: z.string() }),
    },
    {
        name: 'repair_instance',
        description:
            'Re-download and repair missing or broken managed content in an instance. Requires user confirmation before running.',
        schema: z.object({ instance_id: z.string() }),
    },
    {
        name: 'update_launcher',
        description:
            'Download and install the latest launcher update, then restart. Requires user confirmation before running.',
        schema: z.object({}),
    },
]

export function buildLauncherAgentTools(ctx: LauncherAgentContext, confirm: ConfirmationUi) {
    return TOOL_DESCRIPTIONS.map(({ name, description, schema }) =>
        tool(
            async (request) => {
                const needsConfirmation = isConfirmationTool(name)
                if (needsConfirmation) {
                    const approved = await confirm(description, async () => {
                        return executeLauncherAgentTool(name, request, ctx)
                    })
                    if (!approved) {
                        return JSON.stringify({
                            ok: false,
                            error: 'User declined to run this action',
                        })
                    }
                }
                const result = await executeLauncherAgentTool(name, request, ctx)
                return JSON.stringify(result)
            },
            {
                name,
                description,
                schema,
            },
        ),
    )
}

/**
 * Serializes the launcher tool definitions into the OpenAI tool-calling
 * shape expected by the Rust-side `ai_codex_agent_turn` command.
 */
export function toLauncherAgentToolSpecs(tools: LangChainTool[]): Array<{
    type: 'function'
    function: { name: string; description: string; parameters: Record<string, unknown> }
}> {
    return tools.map((tool) => {
        const schema = tool.schema as unknown as Record<string, unknown>
        const parameters =
            schema.parameters && typeof schema.parameters === 'object'
                ? (schema.parameters as Record<string, unknown>)
                : schema.inputSchema && typeof schema.inputSchema === 'object'
                  ? (schema.inputSchema as Record<string, unknown>)
                  : { type: 'object', properties: {} }
        return {
            type: 'function' as const,
            function: {
                name: tool.name,
                description: tool.description ?? '',
                parameters,
            },
        }
    })
}

export type { ToolDescription as LauncherAgentToolDescription }
export { launcherAgentTools, TOOL_DESCRIPTIONS }
