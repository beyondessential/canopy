// The MCP page's address: the tool or prompt chosen and the form's arguments,
// read back into what the form can hold.
// spec: MCP#calling-a-tool

import { describe, variantOf } from "./jsonSchema";
import { type JsonSchema, type McpPrompt, type McpTool, promptSchema } from "./mcp";

export type Kind = "tool" | "prompt";

export interface Choice {
	kind: Kind;
	name: string;
}

export interface AddressRead {
	/** The tool or prompt the address chooses, where the interface offers it. */
	chosen: Choice | null;
	/** The tool or prompt the address names that the interface does not offer. */
	unknown: Choice | null;
	/** The address's arguments that the form can hold. */
	args: Record<string, unknown>;
	/** The arguments left out of `args`, by path, such as `decisions[0].id`. */
	dropped: string[];
	/** Whether the address's arguments are not a JSON object at all. */
	unreadable: boolean;
}

function isRecord(value: unknown): value is Record<string, unknown> {
	return typeof value === "object" && value !== null && !Array.isArray(value);
}

/**
 * `value` cut to what a form built from `schema` can hold: properties the
 * schema does not name, and values of a kind the input does not take, are left
 * out and named by their paths.
 */
export function fitToSchema(
	schema: JsonSchema,
	value: unknown,
	root: JsonSchema = schema,
	path = "",
): { value: unknown; dropped: string[] } {
	const keep = { value, dropped: [] as string[] };
	const drop = { value: undefined, dropped: [path] };
	const { input } = describe(schema, root);
	switch (input.kind) {
		case "string":
			return typeof value === "string" ? keep : drop;
		case "number":
			return typeof value === "number" &&
				Number.isFinite(value) &&
				(!input.integer || Number.isInteger(value))
				? keep
				: drop;
		case "boolean":
			return typeof value === "boolean" ? keep : drop;
		case "enum":
			return input.options.some((option) => option === value) ? keep : drop;
		case "const":
			return value === input.value ? keep : drop;
		case "json":
			return keep;
		case "array": {
			if (!Array.isArray(value)) return drop;
			const items: unknown[] = [];
			const dropped: string[] = [];
			value.forEach((item, index) => {
				const fitted = fitToSchema(input.items, item, root, `${path}[${index}]`);
				if (fitted.value !== undefined) items.push(fitted.value);
				dropped.push(...fitted.dropped);
			});
			return { value: items, dropped };
		}
		case "object": {
			if (!isRecord(value)) return drop;
			const properties = new Map(input.properties);
			const object: Record<string, unknown> = {};
			const dropped: string[] = [];
			for (const [name, item] of Object.entries(value)) {
				const at = path ? `${path}.${name}` : name;
				const property = properties.get(name);
				if (!property) {
					dropped.push(at);
					continue;
				}
				const fitted = fitToSchema(property, item, root, at);
				if (fitted.value !== undefined) object[name] = fitted.value;
				dropped.push(...fitted.dropped);
			}
			return { value: object, dropped };
		}
		case "union": {
			const index = variantOf(value, input.variants, root);
			return index >= 0 ? fitToSchema(input.variants[index].schema, value, root, path) : drop;
		}
	}
}

/** Read the page's address against what the interface offers. A tool is read
 * before a prompt where the address names both. */
export function readAddress(
	params: URLSearchParams,
	tools: readonly McpTool[],
	prompts: readonly McpPrompt[],
): AddressRead {
	const read: AddressRead = {
		chosen: null,
		unknown: null,
		args: {},
		dropped: [],
		unreadable: false,
	};
	const toolName = params.get("tool");
	const promptName = toolName === null ? params.get("prompt") : null;
	let schema: JsonSchema | null = null;
	if (toolName !== null) {
		const tool = tools.find((candidate) => candidate.name === toolName);
		if (tool) {
			read.chosen = { kind: "tool", name: toolName };
			schema = tool.inputSchema;
		} else {
			read.unknown = { kind: "tool", name: toolName };
		}
	} else if (promptName !== null) {
		const prompt = prompts.find((candidate) => candidate.name === promptName);
		if (prompt) {
			read.chosen = { kind: "prompt", name: promptName };
			schema = promptSchema(prompt);
		} else {
			read.unknown = { kind: "prompt", name: promptName };
		}
	}

	const text = params.get("args");
	if (schema === null || text === null || text.trim() === "") return read;
	let given: unknown;
	try {
		given = JSON.parse(text);
	} catch {
		read.unreadable = true;
		return read;
	}
	if (!isRecord(given)) {
		read.unreadable = true;
		return read;
	}
	const fitted = fitToSchema(schema, given);
	read.args = isRecord(fitted.value) ? fitted.value : {};
	read.dropped = fitted.dropped;
	return read;
}

/** The address for a choice and its arguments, leaving out arguments where
 * there are none. */
export function writeAddress(
	chosen: Choice | null,
	args: Record<string, unknown>,
): URLSearchParams {
	const params = new URLSearchParams();
	if (!chosen) return params;
	params.set(chosen.kind, chosen.name);
	if (Object.keys(args).length > 0) params.set("args", JSON.stringify(args));
	return params;
}
