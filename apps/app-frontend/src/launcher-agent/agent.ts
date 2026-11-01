import { tool, type ToolDefinition as LangChainTool } from '@langchain/core/tools'
import { registerHarnessProfile } from 'deepagents/browser'
import { z } from 'zod'

import {
    executeLauncherAgentTool,
    type LauncherAgentContext,
    launcherAgentTools,
} from './tools.ts'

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
        description: 'Start a Mojang browser sign-in for a legacy account. Requires user confirmation before running.',
        schema: z.object({}),
    },
    {
        name: 'set_default_account',
        description: 'Set the default account used for launches. Requires user confirmation before running.',
        schema: z.object({ username: z.string() }),
    },
    {
        name: 'remove_account',
        description: 'Remove an account from the launcher. Requires user confirmation before running.',
        schema: z.object({ username: z.string() }),
    },
    {
        name: 'create_instance',
        description:
            'Create a new Minecraft instance. Requires user confirmation before running.',
        schema: z.object({
            name: z.string(),
            game_version: z.string(),
            loader: z.string().optional(),
            loader_version: z.string().optional(),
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

export function buildLauncherAgentTools(
    ctx: LauncherAgentContext,
    confirm: ConfirmationUi,
) {
    return TOOL_DESCRIPTIONS.map(({ name, description, schema }) =>
        tool(
            async (request) => {
                const needsConfirmation = isConfirmationTool(name)
                if (needsConfirmation) {
                    const approved = await confirm(description, async () => {
                        return executeLauncherAgentTool(name, request, ctx)
                    })
                    if (!approved) {
                        return JSON.stringify({ ok: false, error: 'User declined to run this action' })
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
export function toLauncherAgentToolSpecs(
    tools: LangChainTool[],
): Array<{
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
