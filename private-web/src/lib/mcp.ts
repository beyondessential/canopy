// A client for the fleet query interface on its operator path, as the MCP page
// uses it. The interface is stateless and answers in plain JSON, so each method
// is one POST and none needs `initialize` before it.
// spec: MCP#in-the-operator-interface

import { OPERATOR_MCP_PATH } from "./queryAddresses";
import type { Noun, Verb } from "../types";

/** A JSON Schema, as a tool's inputs are described. */
export type JsonSchema = { [key: string]: unknown };

/** What a tool needs of its caller, as the listing names it. */
export interface Need {
	noun: Noun;
	verb: Verb;
}

/** The `_meta` key a tool's needs are listed under. */
export const NEEDS_META = "canopy/needs";

export interface McpTool {
	name: string;
	title?: string;
	description?: string;
	inputSchema: JsonSchema;
	annotations?: { readOnlyHint?: boolean; [key: string]: unknown };
	_meta?: { [NEEDS_META]?: Need[]; [key: string]: unknown };
}

export interface McpPromptArgument {
	name: string;
	description?: string;
	required?: boolean;
}

export interface McpPrompt {
	name: string;
	title?: string;
	description?: string;
	arguments?: McpPromptArgument[];
}

export interface McpContentBlock {
	type: string;
	text?: string;
	[key: string]: unknown;
}

export interface McpCallResult {
	content?: McpContentBlock[];
	structuredContent?: unknown;
	isError?: boolean;
}

export interface McpPromptMessage {
	role: string;
	content: McpContentBlock;
}

export interface McpPromptResult {
	description?: string;
	messages: McpPromptMessage[];
}

export interface McpServerInfo {
	instructions?: string;
	serverInfo?: { name?: string; version?: string };
}

/**
 * A request the interface refused, or a tool call it answered with an error:
 * the reason it gave, and whatever else it returned with it.
 */
export class McpRefusal extends Error {
	readonly returned: unknown;

	constructor(reason: string, returned?: unknown) {
		super(reason);
		this.name = "McpRefusal";
		this.returned = returned;
	}
}

/** The protocol version the page speaks, for `initialize`. */
const PROTOCOL_VERSION = "2025-06-18";

let nextId = 1;

/** Send one JSON-RPC request and return its result, or throw its refusal. */
async function request<T>(
	method: string,
	params?: unknown,
	signal?: AbortSignal,
): Promise<T> {
	let response: Response;
	try {
		response = await fetch(OPERATOR_MCP_PATH, {
			method: "POST",
			headers: {
				accept: "application/json, text/event-stream",
				"content-type": "application/json",
			},
			body: JSON.stringify({
				jsonrpc: "2.0",
				id: nextId++,
				method,
				...(params === undefined ? {} : { params }),
			}),
			signal,
		});
	} catch (error) {
		if (signal?.aborted) throw error;
		throw new McpRefusal(error instanceof Error ? error.message : String(error));
	}

	const text = await response.text();
	let body: unknown;
	try {
		body = JSON.parse(text);
	} catch {
		throw new McpRefusal(
			text.trim() || `${response.status} ${response.statusText}`.trim(),
		);
	}
	const message = body as {
		result?: T;
		error?: { code?: number; message?: string; data?: unknown };
	};
	if (message.error) {
		throw new McpRefusal(
			message.error.message || `error ${message.error.code ?? ""}`.trim(),
			message.error.data ?? undefined,
		);
	}
	if (!response.ok || !("result" in message)) {
		throw new McpRefusal(`${response.status} ${response.statusText}`.trim(), body);
	}
	return message.result as T;
}

/** The interface's description of itself, its instructions among it. */
export function initialize(signal?: AbortSignal): Promise<McpServerInfo> {
	return request(
		"initialize",
		{
			protocolVersion: PROTOCOL_VERSION,
			capabilities: {},
			clientInfo: { name: "canopy-operator-interface", version: "1" },
		},
		signal,
	);
}

export async function listTools(signal?: AbortSignal): Promise<McpTool[]> {
	return (await request<{ tools: McpTool[] }>("tools/list", {}, signal)).tools;
}

export async function listPrompts(signal?: AbortSignal): Promise<McpPrompt[]> {
	return (await request<{ prompts: McpPrompt[] }>("prompts/list", {}, signal))
		.prompts;
}

/**
 * Call a tool. A result the tool marks as an error is thrown as a refusal like
 * one the interface makes itself: its first text is the reason, and whatever
 * else it returned comes with it.
 */
export async function callTool(
	name: string,
	args: Record<string, unknown>,
	signal?: AbortSignal,
): Promise<McpCallResult> {
	const result = await request<McpCallResult>(
		"tools/call",
		{ name, arguments: args },
		signal,
	);
	if (result.isError) {
		const blocks = result.content ?? [];
		const first = blocks.findIndex((block) => block.type === "text");
		const reason = first >= 0 ? (blocks[first].text ?? "") : "The tool refused the call.";
		const rest = blocks.filter((_, index) => index !== first);
		throw new McpRefusal(
			reason,
			result.structuredContent ?? (rest.length > 0 ? rest : undefined),
		);
	}
	return result;
}

export function getPrompt(
	name: string,
	args: Record<string, string>,
	signal?: AbortSignal,
): Promise<McpPromptResult> {
	return request("prompts/get", { name, arguments: args }, signal);
}

/** What a tool needs, as its listing names it; `null` where it names nothing,
 * which the interface refuses whoever calls. */
export function needsOf(tool: McpTool): Need[] | null {
	const needs = tool._meta?.[NEEDS_META];
	return Array.isArray(needs) ? needs : null;
}

/** Whether a tool writes, which is where its listing says it is not
 * read-only. */
export function writes(tool: McpTool): boolean {
	return tool.annotations?.readOnlyHint === false;
}

/**
 * What a successful call returned, as data: its structured content where it
 * has some, otherwise its one text block read as JSON where it is JSON, and
 * otherwise its content as it came.
 */
export function resultData(result: McpCallResult): unknown {
	if (result.structuredContent !== undefined) return result.structuredContent;
	const blocks = result.content ?? [];
	if (blocks.length === 1 && blocks[0].type === "text") {
		const text = blocks[0].text ?? "";
		try {
			return JSON.parse(text);
		} catch {
			return text;
		}
	}
	return blocks;
}

/** A prompt's arguments as the schema of an object of strings, so a form can
 * be built from them as from a tool's inputs. */
export function promptSchema(prompt: McpPrompt): JsonSchema {
	const args = prompt.arguments ?? [];
	return {
		type: "object",
		properties: Object.fromEntries(
			args.map((argument) => [
				argument.name,
				argument.description
					? { type: "string", description: argument.description }
					: { type: "string" },
			]),
		),
		required: args.filter((argument) => argument.required).map((argument) => argument.name),
	};
}
