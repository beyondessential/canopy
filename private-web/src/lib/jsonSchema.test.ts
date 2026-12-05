import { describe as group, expect, it } from "vitest";
import { describe, initialItem, missingRequired, unwrap, variantOf } from "./jsonSchema";
import type { JsonSchema } from "./mcp";

// Input schemas as the fleet query interface lists them, cut down to the parts
// each test reads.

const DELETE_NOTE: JsonSchema = {
	$defs: {
		NoteKind: {
			description: "Which kind of record a note is on.",
			enum: ["issue", "incident"],
			type: "string",
		},
	},
	properties: {
		kind: {
			anyOf: [{ $ref: "#/$defs/NoteKind" }, { type: "null" }],
			description: "Whether the note is on an issue or an incident.",
		},
		note_id: { description: "The note's id.", type: "string" },
	},
	required: ["note_id"],
	type: "object",
};

const RECORD_MEMORY_ENTRY: JsonSchema = {
	$defs: {
		LinkArg: {
			description: "What an entry is about.",
			oneOf: [
				{
					description: "A group.",
					properties: {
						id: { type: "string" },
						kind: { const: "group", type: "string" },
					},
					required: ["kind", "id"],
					type: "object",
				},
				{
					description: "A check.",
					properties: {
						kind: { const: "check", type: "string" },
						name: { type: "string" },
						source: { type: "string" },
					},
					required: ["kind", "source", "name"],
					type: "object",
				},
			],
		},
	},
	properties: {
		body: { type: "string" },
		link: {
			anyOf: [{ $ref: "#/$defs/LinkArg" }, { type: "null" }],
			description: "What it is about.",
		},
		title: { type: "string" },
	},
	required: ["title", "body"],
	type: "object",
};

const RECORD_DECISIONS: JsonSchema = {
	$defs: {
		DecisionArg: {
			properties: {
				entries: { items: { $ref: "#/$defs/EntryArg" }, type: "array" },
				id: { type: "string" },
				source: { type: "string" },
			},
			required: ["id", "source", "entries"],
			type: "object",
		},
		EntryArg: {
			properties: {
				outcome: { type: "string" },
				workspace_packages: { items: { type: "string" }, type: ["array", "null"] },
			},
			required: ["outcome"],
			type: "object",
		},
	},
	properties: {
		decisions: { items: { $ref: "#/$defs/DecisionArg" }, type: "array" },
	},
	required: ["decisions"],
	type: "object",
};

function property(schema: JsonSchema, name: string): JsonSchema {
	return (schema.properties as Record<string, JsonSchema>)[name];
}

group("describe", () => {
	it("reads an optional input from its null type", () => {
		expect(
			describe({ type: ["integer", "null"], format: "uint64" }, {}).input,
		).toEqual({ kind: "number", integer: true });
		expect(describe({ type: ["boolean", "null"] }, {}).input).toEqual({
			kind: "boolean",
		});
	});

	it("follows a reference through a null branch, keeping the referrer's description", () => {
		const kind = describe(property(DELETE_NOTE, "kind"), DELETE_NOTE);
		expect(kind.input).toEqual({ kind: "enum", options: ["issue", "incident"] });
		expect(kind.description).toBe(
			"Whether the note is on an issue or an incident.",
		);
	});

	it("reads a tagged union as its variants, named by their tags", () => {
		const { input } = describe(property(RECORD_MEMORY_ENTRY, "link"), RECORD_MEMORY_ENTRY);
		expect(input.kind).toBe("union");
		if (input.kind !== "union") return;
		expect(input.variants.map((variant) => variant.label)).toEqual(["group", "check"]);
	});

	it("reads a list of referenced objects", () => {
		const { input } = describe(property(RECORD_DECISIONS, "decisions"), RECORD_DECISIONS);
		expect(input).toEqual({ kind: "array", items: { $ref: "#/$defs/DecisionArg" } });
		const item = describe({ $ref: "#/$defs/DecisionArg" }, RECORD_DECISIONS).input;
		expect(item.kind).toBe("object");
		if (item.kind !== "object") return;
		expect(item.properties.map(([name]) => name)).toEqual(["entries", "id", "source"]);
		expect([...item.required]).toEqual(["id", "source", "entries"]);
	});

	it("takes anything it has no input for as JSON", () => {
		expect(describe({ type: ["string", "integer"] }, {}).input).toEqual({ kind: "json" });
		expect(describe({}, {}).input).toEqual({ kind: "json" });
	});
});

group("initialItem", () => {
	it("starts an object with its tags filled in", () => {
		const { input } = describe(property(RECORD_MEMORY_ENTRY, "link"), RECORD_MEMORY_ENTRY);
		if (input.kind !== "union") throw new Error("not a union");
		expect(initialItem(input.variants[1].schema, RECORD_MEMORY_ENTRY)).toEqual({
			kind: "check",
		});
	});
});

group("variantOf", () => {
	it("finds the variant by its tag", () => {
		const { input } = describe(property(RECORD_MEMORY_ENTRY, "link"), RECORD_MEMORY_ENTRY);
		if (input.kind !== "union") throw new Error("not a union");
		expect(variantOf({ kind: "check" }, input.variants, RECORD_MEMORY_ENTRY)).toBe(1);
		expect(variantOf({ kind: "group", id: "x" }, input.variants, RECORD_MEMORY_ENTRY)).toBe(0);
		expect(variantOf({ kind: "fleet" }, input.variants, RECORD_MEMORY_ENTRY)).toBe(-1);
		expect(variantOf(undefined, input.variants, RECORD_MEMORY_ENTRY)).toBe(-1);
	});
});

group("missingRequired", () => {
	it("names the required inputs left out, however deep", () => {
		expect(missingRequired(RECORD_DECISIONS, {})).toEqual(["decisions"]);
		expect(
			missingRequired(RECORD_DECISIONS, {
				decisions: [
					{ id: "GHSA-1", source: "tamanu", entries: [{ outcome: "will_fix" }] },
					{ id: "GHSA-2", entries: [{ workspace_packages: [] }] },
				],
			}),
		).toEqual(["decisions[1].entries[0].outcome", "decisions[1].source"]);
	});

	it("reads a union's requirements from the variant chosen", () => {
		expect(
			missingRequired(RECORD_MEMORY_ENTRY, { title: "t", body: "b", link: { kind: "check" } }),
		).toEqual(["link.name", "link.source"]);
		expect(missingRequired(RECORD_MEMORY_ENTRY, { title: "t", body: "b" })).toEqual([]);
		expect(
			missingRequired(RECORD_MEMORY_ENTRY, {
				title: "t",
				body: "b",
				link: { kind: "none of them" },
			}),
		).toEqual(["link"]);
	});

	it("names a list item added and not filled in", () => {
		expect(
			missingRequired(RECORD_DECISIONS, {
				decisions: [
					{
						id: "GHSA-1",
						source: "tamanu",
						entries: [{ outcome: "will_fix", workspace_packages: [""] }],
					},
				],
			}),
		).toEqual(["decisions[0].entries[0].workspace_packages[0]"]);
	});
});

group("unwrap", () => {
	it("joins wrapped lines and keeps paragraphs", () => {
		expect(unwrap("Restrict to one\napplication's id.\n\nSecond  \n paragraph.")).toEqual([
			"Restrict to one application's id.",
			"Second paragraph.",
		]);
	});
});
