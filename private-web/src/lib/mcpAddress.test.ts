import { describe, expect, it } from "vitest";
import type { JsonSchema, McpPrompt, McpTool } from "./mcp";
import { readAddress, writeAddress } from "./mcpAddress";

const FIND_SERVERS: McpTool = {
	name: "find_servers",
	inputSchema: {
		properties: {
			include_archived: { type: ["boolean", "null"] },
			limit: { format: "uint64", minimum: 0, type: ["integer", "null"] },
			query: { type: ["string", "null"] },
			rank: { anyOf: [{ enum: ["production", "test"], type: "string" }, { type: "null" }] },
		},
		type: "object",
	},
};

const RECORD_DECISIONS: McpTool = {
	name: "record_vulnerability_decisions",
	inputSchema: {
		$defs: {
			DecisionArg: {
				properties: {
					id: { type: "string" },
					link: { $ref: "#/$defs/LinkArg" },
				},
				required: ["id"],
				type: "object",
			},
			LinkArg: {
				oneOf: [
					{
						properties: {
							id: { type: "string" },
							kind: { const: "group", type: "string" },
						},
						required: ["kind", "id"],
						type: "object",
					},
					{
						properties: {
							kind: { const: "check", type: "string" },
							name: { type: "string" },
						},
						required: ["kind", "name"],
						type: "object",
					},
				],
			},
		},
		properties: {
			decisions: { items: { $ref: "#/$defs/DecisionArg" }, type: "array" },
		},
		required: ["decisions"],
		type: "object",
	} satisfies JsonSchema,
};

const TRIAGE: McpPrompt = {
	name: "triage_vulnerabilities",
	arguments: [{ name: "focus" }, { name: "group_id", required: true }],
};

function read(search: string) {
	return readAddress(new URLSearchParams(search), [FIND_SERVERS, RECORD_DECISIONS], [TRIAGE]);
}

function address(chosen: Record<string, string>, args: unknown): string {
	return new URLSearchParams({ ...chosen, args: JSON.stringify(args) }).toString();
}

describe("readAddress", () => {
	it("chooses the tool the address names and fills its arguments", () => {
		expect(
			read(address({ tool: "find_servers" }, { query: "central", limit: 20, rank: "test" })),
		).toEqual({
			chosen: { kind: "tool", name: "find_servers" },
			unknown: null,
			args: { query: "central", limit: 20, rank: "test" },
			dropped: [],
			unreadable: false,
		});
	});

	it("chooses a prompt, holding its arguments as strings", () => {
		const result = read(address({ prompt: "triage_vulnerabilities" }, { focus: "x", group_id: 3 }));
		expect(result.chosen).toEqual({ kind: "prompt", name: "triage_vulnerabilities" });
		expect(result.args).toEqual({ focus: "x" });
		expect(result.dropped).toEqual(["group_id"]);
	});

	it("names a tool or prompt the interface does not offer", () => {
		expect(read("tool=find_everything&args=%7B%7D")).toMatchObject({
			chosen: null,
			unknown: { kind: "tool", name: "find_everything" },
			args: {},
		});
		expect(read("prompt=nope").unknown).toEqual({ kind: "prompt", name: "nope" });
	});

	it("names and leaves out arguments of the wrong kind or that the tool does not take", () => {
		const result = read(
			address({ tool: "find_servers" }, {
				query: "central",
				limit: 1.5,
				rank: "staging",
				include_archived: "yes",
				colour: "green",
			}),
		);
		expect(result.args).toEqual({ query: "central" });
		expect(result.dropped.sort()).toEqual(["colour", "include_archived", "limit", "rank"]);
	});

	it("names what it leaves out of nested inputs by their paths", () => {
		const result = read(
			address({ tool: "record_vulnerability_decisions" }, {
				decisions: [
					{ id: "GHSA-1", link: { kind: "group", id: "g" }, extra: 1 },
					"GHSA-2",
					{ id: "GHSA-3", link: { kind: "machine", id: "m" } },
				],
			}),
		);
		expect(result.args).toEqual({
			decisions: [{ id: "GHSA-1", link: { kind: "group", id: "g" } }, { id: "GHSA-3" }],
		});
		expect(result.dropped).toEqual(["decisions[0].extra", "decisions[1]", "decisions[2].link"]);
	});

	it("says where the arguments are not a JSON object", () => {
		for (const args of ["{query", "[1]", "7"]) {
			expect(
				read(new URLSearchParams({ tool: "find_servers", args }).toString()),
			).toMatchObject({ chosen: { name: "find_servers" }, args: {}, unreadable: true });
		}
	});
});

describe("writeAddress", () => {
	it("writes the choice and its arguments, and reads back to them", () => {
		const params = writeAddress({ kind: "tool", name: "find_servers" }, { query: "" });
		expect(params.get("tool")).toBe("find_servers");
		expect(read(params.toString()).args).toEqual({ query: "" });
	});

	it("leaves out arguments where there are none, and everything where nothing is chosen", () => {
		expect(writeAddress({ kind: "prompt", name: "triage_vulnerabilities" }, {}).toString()).toBe(
			"prompt=triage_vulnerabilities",
		);
		expect(writeAddress(null, { query: "x" }).toString()).toBe("");
	});
});
