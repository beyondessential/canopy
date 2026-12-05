// Reading a JSON Schema as the inputs of a form: what kind of input each part
// takes, and which required parts a value is missing. Covers the shapes a
// fleet query tool's inputs take as schemars writes them: `$ref` into `$defs`,
// `Option<T>` as a `null` type or a `null` branch, enums, tagged unions as
// `oneOf` with a `const` tag, and lists and objects of further inputs.
// spec: MCP#calling-a-tool

import type { JsonSchema } from "./mcp";

/** What kind of input a part of a schema takes. */
export type Input =
	| { kind: "string" }
	| { kind: "number"; integer: boolean }
	| { kind: "boolean" }
	| { kind: "enum"; options: readonly (string | number | boolean)[] }
	| { kind: "const"; value: unknown }
	| { kind: "array"; items: JsonSchema }
	| { kind: "object"; properties: [string, JsonSchema][]; required: Set<string> }
	| { kind: "union"; variants: Variant[] }
	/** Anything else, entered as JSON. */
	| { kind: "json" };

export interface Variant {
	label: string;
	schema: JsonSchema;
}

export interface Described {
	input: Input;
	description?: string;
}

function isSchema(value: unknown): value is JsonSchema {
	return typeof value === "object" && value !== null && !Array.isArray(value);
}

/** The schema a `$ref` points at within `root`, or `undefined` where it points
 * somewhere this does not follow. */
function deref(ref: string, root: JsonSchema): JsonSchema | undefined {
	if (!ref.startsWith("#/")) return undefined;
	let node: unknown = root;
	for (const raw of ref.slice(2).split("/")) {
		const part = raw.replace(/~1/g, "/").replace(/~0/g, "~");
		if (!isSchema(node)) return undefined;
		node = node[part];
	}
	return isSchema(node) ? node : undefined;
}

/** `schema` with any `$ref` followed, keeping the referring schema's own
 * description over the target's. */
export function resolve(schema: JsonSchema, root: JsonSchema): JsonSchema {
	const seen = new Set<string>();
	let current = schema;
	while (typeof current.$ref === "string" && !seen.has(current.$ref)) {
		seen.add(current.$ref);
		const target = deref(current.$ref, root);
		if (!target) break;
		const { $ref: _, ...rest } = current;
		current = { ...target, ...rest };
	}
	return current;
}

function isNullSchema(schema: unknown): boolean {
	return isSchema(schema) && schema.type === "null";
}

/** What a variant of a union is called: the value of its `const` tag, or the
 * first line of its description. */
function variantLabel(schema: JsonSchema, root: JsonSchema, index: number): string {
	const properties = isSchema(schema.properties) ? schema.properties : {};
	for (const property of Object.values(properties)) {
		if (isSchema(property)) {
			const resolved = resolve(property, root);
			if ("const" in resolved) return String(resolved.const);
		}
	}
	if (typeof schema.type === "string") return schema.type;
	if (typeof schema.description === "string") {
		return schema.description.split("\n")[0];
	}
	return `Option ${index + 1}`;
}

const described = new WeakMap<JsonSchema, WeakMap<JsonSchema, Described>>();

/** What kind of input `schema` takes, and its description. A schema is read
 * once for each root it is read under: a form describes its fields on every
 * render, and schemas are never changed once listed. */
export function describe(schema: JsonSchema, root: JsonSchema): Described {
	let byRoot = described.get(root);
	if (!byRoot) {
		byRoot = new WeakMap();
		described.set(root, byRoot);
	}
	let found = byRoot.get(schema);
	if (!found) {
		found = describeAfresh(schema, root);
		byRoot.set(schema, found);
	}
	return found;
}

function describeAfresh(schema: JsonSchema, root: JsonSchema): Described {
	const resolved = resolve(schema, root);
	const description =
		typeof resolved.description === "string" ? resolved.description : undefined;

	const branches = Array.isArray(resolved.anyOf)
		? resolved.anyOf
		: Array.isArray(resolved.oneOf)
			? resolved.oneOf
			: null;
	if (branches) {
		const kept = branches.filter(
			(branch): branch is JsonSchema => isSchema(branch) && !isNullSchema(branch),
		);
		if (kept.length === 1) {
			const inner = describe(kept[0], root);
			return { input: inner.input, description: description ?? inner.description };
		}
		return {
			input: {
				kind: "union",
				variants: kept.map((branch, index) => {
					const variant = resolve(branch, root);
					return { label: variantLabel(variant, root, index), schema: variant };
				}),
			},
			description,
		};
	}

	if ("const" in resolved) return { input: { kind: "const", value: resolved.const }, description };

	if (Array.isArray(resolved.enum)) {
		const options = resolved.enum.filter(
			(option): option is string | number | boolean =>
				typeof option === "string" ||
				typeof option === "number" ||
				typeof option === "boolean",
		);
		return { input: { kind: "enum", options }, description };
	}

	const types = (Array.isArray(resolved.type) ? resolved.type : [resolved.type]).filter(
		(type) => type !== "null" && type !== undefined,
	);
	const type =
		types.length === 1
			? types[0]
			: types.length === 0 && isSchema(resolved.properties)
				? "object"
				: undefined;

	switch (type) {
		case "string":
			return { input: { kind: "string" }, description };
		case "integer":
			return { input: { kind: "number", integer: true }, description };
		case "number":
			return { input: { kind: "number", integer: false }, description };
		case "boolean":
			return { input: { kind: "boolean" }, description };
		case "array":
			return {
				input: {
					kind: "array",
					items: isSchema(resolved.items) ? resolved.items : {},
				},
				description,
			};
		case "object": {
			if (!isSchema(resolved.properties)) return { input: { kind: "json" }, description };
			const properties = Object.entries(resolved.properties).filter(
				(entry): entry is [string, JsonSchema] => isSchema(entry[1]),
			);
			const required = new Set(
				Array.isArray(resolved.required)
					? resolved.required.filter((name): name is string => typeof name === "string")
					: [],
			);
			return { input: { kind: "object", properties, required }, description };
		}
		default:
			return { input: { kind: "json" }, description };
	}
}

function isRecord(value: unknown): value is Record<string, unknown> {
	return typeof value === "object" && value !== null && !Array.isArray(value);
}

/** The value an object of `schema` starts as: its `const` tags filled in. */
export function initialObject(
	schema: JsonSchema,
	root: JsonSchema,
): Record<string, unknown> {
	const { input } = describe(schema, root);
	const value: Record<string, unknown> = {};
	if (input.kind !== "object") return value;
	for (const [name, property] of input.properties) {
		const inner = describe(property, root).input;
		if (inner.kind === "const") value[name] = inner.value;
	}
	return value;
}

/** The value a new item of a list starts as. */
export function initialItem(schema: JsonSchema, root: JsonSchema): unknown {
	const { input } = describe(schema, root);
	switch (input.kind) {
		case "object":
			return initialObject(schema, root);
		case "array":
			return [];
		case "boolean":
			return false;
		case "string":
			return "";
		case "enum":
			return input.options[0] ?? null;
		case "const":
			return input.value;
		default:
			return null;
	}
}

/** Whether `value` fits a variant: every `const` tag of it matches, and every
 * property it requires is there. */
function fitsVariant(value: unknown, variant: JsonSchema, root: JsonSchema): boolean {
	const { input } = describe(variant, root);
	if (input.kind !== "object") {
		switch (input.kind) {
			case "string":
				return typeof value === "string";
			case "number":
				return typeof value === "number";
			case "boolean":
				return typeof value === "boolean";
			case "array":
				return Array.isArray(value);
			default:
				return false;
		}
	}
	if (!isRecord(value)) return false;
	let tagged = false;
	for (const [name, property] of input.properties) {
		const inner = describe(property, root).input;
		if (inner.kind === "const") {
			if (value[name] !== inner.value) return false;
			tagged = true;
		}
	}
	return tagged || [...input.required].every((name) => name in value);
}

/** The index of the variant `value` is an instance of, or -1 for none. */
export function variantOf(
	value: unknown,
	variants: readonly Variant[],
	root: JsonSchema,
): number {
	if (value === undefined) return -1;
	return variants.findIndex((variant) => fitsVariant(value, variant.schema, root));
}

/**
 * The required inputs `value` leaves out, as paths such as
 * `decisions[0].source`, so a form can be held back until they are given.
 */
export function missingRequired(
	schema: JsonSchema,
	value: unknown,
	root: JsonSchema = schema,
	path = "",
): string[] {
	const { input } = describe(schema, root);
	switch (input.kind) {
		case "object": {
			if (!isRecord(value)) return [];
			const missing: string[] = [];
			for (const [name, property] of input.properties) {
				const at = path ? `${path}.${name}` : name;
				if (value[name] === undefined) {
					if (input.required.has(name)) missing.push(at);
				} else {
					missing.push(...missingRequired(property, value[name], root, at));
				}
			}
			return missing;
		}
		case "array":
			// An item added and not yet filled in is missing, as nothing leaves
			// a list item out.
			return Array.isArray(value)
				? value.flatMap((item, index) => {
						const at = `${path}[${index}]`;
						return item === undefined || item === null || item === ""
							? [at]
							: missingRequired(input.items, item, root, at);
					})
				: [];
		case "union": {
			const index = variantOf(value, input.variants, root);
			if (index >= 0) return missingRequired(input.variants[index].schema, value, root, path);
			return value === undefined ? [] : [path];
		}
		default:
			return [];
	}
}

/**
 * A description as one-line text with paragraphs kept: schemars carries a doc
 * comment's line wrapping into its descriptions, which is not meant as breaks.
 */
export function unwrap(description: string): string[] {
	return description
		.split(/\n\s*\n/)
		.map((paragraph) => paragraph.replace(/\s*\n\s*/g, " ").trim())
		.filter((paragraph) => paragraph.length > 0);
}
