import {
    BaseChatModel,
    type BaseChatModelCallOptions,
    type BindToolsInput,
} from '@langchain/core/language_models/chat_models'
import { AIMessage, type BaseMessage } from '@langchain/core/messages'
import type { ChatResult } from '@langchain/core/outputs'
import { convertToOpenAITool } from '@langchain/core/utils/function_calling'

import { type ChatMessageLite,launcherAgentChatWithTools } from './chat'

interface ModelOptions extends BaseChatModelCallOptions {
    tools?: Record<string, unknown>[]
}

function serializeMessage(message: BaseMessage): ChatMessageLite {
    const type = message.type
    return {
        role: type === 'human' ? 'user' : type === 'ai' ? 'assistant' : type,
        content:
            typeof message.content === 'string'
                ? message.content
                : message.content
                      .filter((block) => block.type === 'text')
                      .map((block) => String(block.text ?? ''))
                      .join('\n'),
    }
}

/**
 * Chat model adapter for the launcher home agent. Unlike the LogAgent
 * model - which is bound to a fixed crash-analysis session on the Rust side
 * - this model just forwards the whole conversation through the launcher's
 * general AI provider and relies on the model's own tool-calling output,
 * which the frontend agent loop then executes against `launcherAgentTools`.
 */
export class LauncherAgentModel extends BaseChatModel<ModelOptions> {
    modelName = 'wisp-launcher-agent'

    constructor(private options: { providerId?: string; modelId?: string } = {}) {
        super({ callbacks: [], disableStreaming: true })
    }

    _llmType() {
        return 'wisp-launcher-agent'
    }

    get callKeys() {
        return [...super.callKeys, 'tools']
    }

    bindTools(tools: BindToolsInput[]) {
        return this.withConfig({ tools: tools.map((tool) => convertToOpenAITool(tool)) })
    }

    async _generate(
        messages: BaseMessage[],
        options: this['ParsedCallOptions'],
    ): Promise<ChatResult> {
        options.signal?.throwIfAborted()
        const tools = (options.tools ?? []) as Record<string, unknown>[]
        const result = await launcherAgentChatWithTools(
            messages.map(serializeMessage),
            tools,
            this.options,
        )
        options.signal?.throwIfAborted()
        const message = new AIMessage({
            content: result.content,
            tool_calls: result.tool_calls?.map((call) => ({ ...call, type: 'tool_call' as const })),
        })
        return { generations: [{ text: result.content, message }] }
    }
}
