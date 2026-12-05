import { fireEvent, render, screen, within } from "@testing-library/react";
import { useState } from "react";
import { describe, expect, it } from "vitest";
import type { JsonSchema } from "../lib/mcp";
import SchemaForm from "./SchemaForm";

// Input schemas as the fleet query interface lists them, cut down to the parts
// each test reads.

const FIND_SERVERS: JsonSchema = {
	properties: {
		include_archived: {
			description: "Include archived applications. Defaults to false.",
			type: ["boolean", "null"],
		},
		limit: {
			description: "Max results to return (default 200).",
			format: "uint64",
			minimum: 0,
			type: ["integer", "null"],
		},
		query: {
			description: "Free-text term matched against name,\nhost, or id.",
			type: ["string", "null"],
		},
	},
	type: "object",
};

const DELETE_NOTE: JsonSchema = {
	$defs: { NoteKind: { enum: ["issue", "incident"], type: "string" } },
	properties: {
		kind: { anyOf: [{ $ref: "#/$defs/NoteKind" }, { type: "null" }] },
		note_id: { type: "string" },
	},
	required: ["note_id"],
	type: "object",
};

const RECORD_MEMORY_ENTRY: JsonSchema = {
	$defs: {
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
						source: { type: "string" },
					},
					required: ["kind", "source", "name"],
					type: "object",
				},
			],
		},
	},
	properties: {
		link: { anyOf: [{ $ref: "#/$defs/LinkArg" }, { type: "null" }] },
	},
	type: "object",
};

const RECORD_DECISIONS: JsonSchema = {
	$defs: {
		DecisionArg: {
			properties: {
				entries: { items: { $ref: "#/$defs/EntryArg" }, type: "array" },
				id: { type: "string" },
			},
			required: ["id", "entries"],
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

/** The form, holding its arguments as a page would, with them on show. */
function Harness({ schema }: { schema: JsonSchema }) {
	const [args, setArgs] = useState<Record<string, unknown>>({});
	return (
		<>
			<SchemaForm schema={schema} value={args} onChange={setArgs} />
			<output data-testid="args">{JSON.stringify(args)}</output>
		</>
	);
}

function args(): unknown {
	return JSON.parse(screen.getByTestId("args").textContent ?? "");
}

function type(label: RegExp, text: string) {
	fireEvent.change(screen.getByRole("textbox", { name: label }), {
		target: { value: text },
	});
}

function choose(label: RegExp, option: string) {
	fireEvent.mouseDown(screen.getByRole("combobox", { name: label }));
	fireEvent.click(within(screen.getByRole("listbox")).getByRole("option", { name: option }));
}

describe("SchemaForm", () => {
	it("leaves an optional input out until it is filled, and again once emptied", () => {
		render(<Harness schema={FIND_SERVERS} />);
		expect(args()).toEqual({});
		type(/^query/, "central");
		fireEvent.change(screen.getByRole("spinbutton", { name: /^limit/ }), {
			target: { value: "20" },
		});
		expect(args()).toEqual({ query: "central", limit: 20 });
		type(/^query/, "");
		expect(args()).toEqual({ limit: 20 });
	});

	it("sends an optional string empty once marked, and leaves it out again", () => {
		render(<Harness schema={FIND_SERVERS} />);
		const toggle = screen.getByRole("button", { name: "Send query empty" });
		fireEvent.click(toggle);
		expect(args()).toEqual({ query: "" });
		expect(toggle.getAttribute("aria-pressed")).toBe("true");
		fireEvent.click(toggle);
		expect(args()).toEqual({});
		type(/^query/, "central");
		expect(screen.queryByRole("button", { name: "Send query empty" })).toBeNull();
	});

	it("shows a field's description as its helper text, unwrapped", () => {
		render(<Harness schema={FIND_SERVERS} />);
		expect(
			screen.getByText("Free-text term matched against name, host, or id."),
		).toBeTruthy();
	});

	it("refuses a fraction in a whole-number input and leaves it out", () => {
		render(<Harness schema={FIND_SERVERS} />);
		fireEvent.change(screen.getByRole("spinbutton", { name: /^limit/ }), {
			target: { value: "1.5" },
		});
		expect(screen.getByText("Not a whole number")).toBeTruthy();
		expect(args()).toEqual({});
	});

	it("goes from left out to true to false and back on an optional checkbox", () => {
		render(<Harness schema={FIND_SERVERS} />);
		const box = screen.getByRole("checkbox", { name: "include_archived" });
		fireEvent.click(box);
		expect(args()).toEqual({ include_archived: true });
		fireEvent.click(box);
		expect(args()).toEqual({ include_archived: false });
		fireEvent.click(box);
		expect(args()).toEqual({});
	});

	it("offers an enum behind a reference as a select", () => {
		render(<Harness schema={DELETE_NOTE} />);
		choose(/^kind/, "incident");
		expect(args()).toEqual({ kind: "incident" });
		choose(/^kind/, "None");
		expect(args()).toEqual({});
	});

	it("fills a union's tag from the variant chosen and asks for that variant's inputs", () => {
		render(<Harness schema={RECORD_MEMORY_ENTRY} />);
		choose(/^link/, "check");
		expect(args()).toEqual({ link: { kind: "check" } });
		expect(screen.queryByRole("textbox", { name: /^id/ })).toBeNull();
		type(/^source/, "alertd");
		type(/^name/, "disk-space");
		expect(args()).toEqual({ link: { kind: "check", source: "alertd", name: "disk-space" } });
		choose(/^link/, "group");
		expect(args()).toEqual({ link: { kind: "group" } });
		expect(screen.getByRole("textbox", { name: /^id/ })).toBeTruthy();
	});

	it("builds lists of objects holding lists of their own", () => {
		render(<Harness schema={RECORD_DECISIONS} />);
		fireEvent.click(screen.getByRole("button", { name: "Add to decisions" }));
		expect(args()).toEqual({ decisions: [{}] });
		type(/^id/, "GHSA-1");
		fireEvent.click(screen.getByRole("button", { name: "Add to entries" }));
		type(/^outcome/, "will_fix");
		fireEvent.click(screen.getByRole("button", { name: "Add to workspace_packages" }));
		type(/^workspace_packages\[0\]/, "@tamanu/central-server");
		expect(args()).toEqual({
			decisions: [
				{
					id: "GHSA-1",
					entries: [{ outcome: "will_fix", workspace_packages: ["@tamanu/central-server"] }],
				},
			],
		});

		fireEvent.click(screen.getByRole("button", { name: "Remove workspace_packages[0]" }));
		expect(args()).toEqual({ decisions: [{ id: "GHSA-1", entries: [{ outcome: "will_fix" }] }] });
		fireEvent.click(screen.getByRole("button", { name: "Remove decisions[0]" }));
		expect(args()).toEqual({ decisions: [] });
	});

	it("fills its inputs from arguments given from outside", () => {
		function Given() {
			const [value, setValue] = useState<Record<string, unknown>>({ query: "x", limit: 5 });
			return (
				<>
					<SchemaForm schema={FIND_SERVERS} value={value} onChange={setValue} />
					<button type="button" onClick={() => setValue({ limit: 7 })}>
						replace
					</button>
				</>
			);
		}
		render(<Given />);
		expect(
			(screen.getByRole("spinbutton", { name: /^limit/ }) as HTMLInputElement).value,
		).toBe("5");
		fireEvent.click(screen.getByRole("button", { name: "replace" }));
		expect(
			(screen.getByRole("spinbutton", { name: /^limit/ }) as HTMLInputElement).value,
		).toBe("7");
		expect((screen.getByRole("textbox", { name: /^query/ }) as HTMLInputElement).value).toBe(
			"",
		);
	});
});
