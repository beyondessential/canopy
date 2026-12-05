// The fleet query interface's page in the operator interface: browsing its
// tools and prompts, calling a tool as the operator, and connecting a client.
//
// Spec: `.workhorse/specs/private-server/mcp.md` (id `MCP`), "In the operator
// interface".

import { randomUUID } from "node:crypto";
import type { Page } from "@playwright/test";
import { expect, test } from "./test-fixtures";
import { asLevel } from "./access";
import { resetSeededTables, seedMachine, seedServerGroup } from "./seed";
import { modeControl, raiseTo } from "./safety";

// A tool's grade is on its control, so these start where an operator does.
test.use({ safetyMode: "read-only" });

/** The internet-facing address the e2e stack is configured with. */
const PUBLIC_URL = "https://api.e2e.invalid";

const toolList = (page: Page) => page.getByRole("list").filter({ hasText: "Tools" });

const heading = (page: Page, name: string) =>
	page.getByRole("heading", { level: 2, name, exact: true });

const field = (page: Page, name: string) =>
	page.getByRole("textbox", { name: new RegExp(`^${name}`) });

const callButton = (page: Page) => page.getByRole("button", { name: "Call", exact: true });

/** The page's address for a tool and the arguments its form holds. */
function addressOf(tool: string, args?: unknown, kind: "tool" | "prompt" = "tool"): string {
	const params = new URLSearchParams({ [kind]: tool });
	if (args !== undefined) params.set("args", JSON.stringify(args));
	return `/query/mcp?${params}`;
}

/** Count the tool calls and prompt renders the page makes from here on. */
function countCalls(page: Page): () => number {
	let calls = 0;
	page.on("request", (request) => {
		if (!request.url().endsWith("/api/mcp")) return;
		const method = request.postDataJSON()?.method;
		if (method === "tools/call" || method === "prompts/get") calls += 1;
	});
	return () => calls;
}

test.describe("MCP page", () => {
	test("opens on the instructions and browses each tool, marking those that write", async ({
		page,
	}) => {
		await page.goto("/query/mcp");
		await expect(heading(page, "Instructions")).toBeVisible();

		await toolList(page).getByRole("button", { name: "find_machines" }).click();
		await expect(heading(page, "find_machines")).toBeVisible();
		await expect(page.getByText(/Find machines \(the boxes applications run on\)/)).toBeVisible();
		await expect(field(page, "query")).toBeVisible();
		await expect(page.getByRole("spinbutton", { name: "limit" })).toBeVisible();
		await expect(
			toolList(page).getByRole("button", { name: "find_machines" }),
		).not.toContainText("write");

		const writer = toolList(page).getByRole("button", { name: /^record_memory_entry/ });
		await expect(writer).toContainText("write");
		await writer.click();
		await expect(heading(page, "record_memory_entry")).toBeVisible();
		await expect(field(page, "title")).toBeVisible();

		// Coming back from the Connect tab keeps what was chosen and typed.
		await field(page, "title").fill("Kept across tabs");
		await page.getByRole("tab", { name: "Connect" }).click();
		await expect(heading(page, "record_memory_entry")).toBeHidden();
		await page.getByRole("tab", { name: "Tools" }).click();
		await expect(field(page, "title")).toHaveValue("Kept across tabs");
		await expect(field(page, "body")).toBeVisible();
	});

	test("calls a read tool, and an id in its result opens its record", async ({
		page,
		sql,
	}) => {
		await resetSeededTables(sql);
		const machine = await seedMachine(sql, { name: `mcp-box-${randomUUID().slice(0, 8)}` });

		await page.goto("/query/mcp");
		await toolList(page).getByRole("button", { name: "find_machines" }).click();
		await field(page, "query").fill(machine.name);
		await expect(page).toHaveURL(/tool=find_machines/);
		await expect(page).toHaveURL(new RegExp(`args=.*${machine.name}`));

		// A read tool asks for no raise.
		await callButton(page).click();
		await expect(page.getByText("Result", { exact: true })).toBeVisible();
		await expect(modeControl(page)).toContainText(/read-only/i);

		const link = page.getByRole("link", { name: `"${machine.id}"` });
		await expect(link).toHaveAttribute("title", "Open machine");
		await page.getByRole("button", { name: "Fold machines" }).click();
		await expect(link).toHaveCount(0);
		// The next call's result is shown unfolded, whatever the last was left as.
		await callButton(page).click();
		await expect(link).toBeVisible();
		await link.click();
		await expect(page).toHaveURL(new RegExp(`/fleet/machines/${machine.id}$`));
		await expect(page.getByRole("heading", { level: 1, name: new RegExp(machine.name) })).toBeVisible();
	});

	test("calls a write tool once raised to write", async ({ page, sql }) => {
		const title = `Recorded from the MCP page ${randomUUID()}`;
		await page.goto(addressOf("record_memory_entry"));
		await field(page, "title").fill(title);
		await field(page, "body").fill("What a later investigator would rediscover.");

		await callButton(page).click();
		const dialog = page.getByRole("dialog");
		await expect(dialog).toContainText("This action needs write mode");
		await dialog.getByRole("button", { name: "Continue in write mode" }).click();

		await expect(page.getByText("Result", { exact: true })).toBeVisible();
		await expect(modeControl(page)).toContainText(/write/i);
		const rows = await sql.query<{ title: string }>(
			"SELECT title FROM memory_entries WHERE title = $1",
			[title],
		);
		expect(rows).toHaveLength(1);
	});

	test("shows why a call was refused, with what the refusal returned", async ({
		page,
		sql,
	}) => {
		const group = await seedServerGroup(sql, { name: `mcp-stale-${randomUUID().slice(0, 8)}` });
		await page.goto(
			addressOf("replace_notes", { id: group.id, kind: "group", notes: "New notes", revision: 99 }),
		);
		await raiseTo(page, "write");
		await callButton(page).click();

		await expect(page.getByText("Refused", { exact: true })).toBeVisible();
		await expect(page.getByRole("alert")).toContainText(/revision/i);
		await expect(page.getByText(/"current"/)).toBeVisible();
		await expect(page.getByRole("button", { name: "Copy what it returned" })).toBeVisible();
	});

	test("leaves out the call for a tool the caller may not call", async ({ page }) => {
		// An `everyone` caller reads neither the audit log nor writes memory.
		await asLevel(page, "all");

		await page.goto(addressOf("find_audit_entries"));
		await expect(heading(page, "find_audit_entries")).toBeVisible();
		await expect(callButton(page)).toHaveCount(0);

		await page.goto(addressOf("record_memory_entry"));
		await expect(heading(page, "record_memory_entry")).toBeVisible();
		await expect(callButton(page)).toHaveCount(0);

		await page.goto(addressOf("find_machines"));
		await expect(heading(page, "find_machines")).toBeVisible();
		await expect(callButton(page)).toBeVisible();
	});

	test("opening an address chooses the tool and fills its form without calling it", async ({
		page,
	}) => {
		const calls = countCalls(page);
		await page.goto(addressOf("find_machines", { query: "kiribati", limit: 5 }));

		await expect(heading(page, "find_machines")).toBeVisible();
		await expect(field(page, "query")).toHaveValue("kiribati");
		await expect(page.getByRole("spinbutton", { name: "limit" })).toHaveValue("5");
		await expect(callButton(page)).toBeEnabled();
		await expect(page.getByText("Result", { exact: true })).toHaveCount(0);
		expect(calls()).toBe(0);
	});

	test("opening an address chooses the prompt and fills its form without rendering it", async ({
		page,
	}) => {
		const calls = countCalls(page);
		await page.goto(addressOf("triage_vulnerabilities", { repository: "canopy" }, "prompt"));

		await expect(heading(page, "triage_vulnerabilities")).toBeVisible();
		await expect(field(page, "repository")).toHaveValue("canopy");
		await expect(page.getByRole("button", { name: "Render", exact: true })).toBeEnabled();
		await expect(page.getByText("Messages", { exact: true })).toHaveCount(0);
		expect(calls()).toBe(0);
	});

	test("says so when the address names a tool not offered", async ({ page }) => {
		await page.goto(addressOf("no_such_tool"));
		await expect(page.getByRole("alert")).toContainText(
			"No tool named no_such_tool is offered.",
		);
		await expect(callButton(page)).toHaveCount(0);
	});

	test("names the arguments in the address the form cannot hold, and leaves them out", async ({
		page,
	}) => {
		await page.goto(addressOf("find_machines", { query: "tonga", colour: "green" }));
		await expect(page.getByRole("alert")).toContainText(
			"Left out arguments the form cannot hold: colour",
		);
		await expect(field(page, "query")).toHaveValue("tonga");

		// The arguments the form makes, as the tool would receive them.
		await page.getByText("Arguments", { exact: true }).click();
		const made = page.getByText(/"query": "tonga"/);
		await expect(made).toBeVisible();
		await expect(made).not.toContainText("colour");
		await expect(page.getByRole("button", { name: "Copy arguments" })).toBeVisible();
	});

	test("renders a prompt from its arguments", async ({ page }) => {
		await page.goto("/query/mcp");
		await page.getByRole("button", { name: "triage_vulnerabilities" }).click();
		await expect(heading(page, "triage_vulnerabilities")).toBeVisible();

		const render = page.getByRole("button", { name: "Render", exact: true });
		await expect(render).toBeDisabled();
		await field(page, "repository").fill("canopy");
		await render.click();

		await expect(page.getByText("Messages", { exact: true })).toBeVisible();
		await expect(page.getByText("user", { exact: true })).toBeVisible();
		await expect(
			page.getByText(/Triage the open vulnerabilities of the `canopy` repository/),
		).toBeVisible();
	});
});

test.describe("MCP page's Connect tab", () => {
	test("gives each address with a client configuration, the internet-facing one with a token", async ({
		page,
		baseURL,
	}) => {
		await page.goto("/query/mcp");
		await page.getByRole("tab", { name: "Connect" }).click();

		await expect(page.getByRole("textbox", { name: "On the tailnet" })).toHaveValue(
			`${baseURL}/api/mcp`,
		);
		await expect(page.getByRole("textbox", { name: "With a token" })).toHaveValue(
			`${PUBLIC_URL}/mcp`,
		);
		await expect(
			page.getByText(
				`claude mcp add --transport http --header "Authorization: Bearer <token>" canopy ${PUBLIC_URL}/mcp`,
			),
		).toBeVisible();
		await expect(
			page.getByText(`claude mcp add --transport http canopy ${baseURL}/api/mcp`),
		).toBeVisible();
		await page.getByRole("link", { name: "Principals" }).click();
		await expect(page).toHaveURL(/\/settings\/access\/principals$/);
	});

	test("gives only the tailnet address without an internet-facing address", async ({
		page,
	}) => {
		await page.route("**/api/commons/public_url", (route) =>
			route.fulfill({ json: null }),
		);
		await page.goto("/query/mcp");
		await page.getByRole("tab", { name: "Connect" }).click();

		await expect(page.getByRole("textbox", { name: "On the tailnet" })).toBeVisible();
		await expect(page.getByRole("textbox", { name: "With a token" })).toHaveCount(0);
		await expect(page.getByText("Authorization")).toHaveCount(0);
	});

	test("names Principals without linking it for a caller who cannot read principals", async ({
		page,
	}) => {
		let answered = false;
		await asLevel(page, "all", () => {
			answered = true;
		});
		await page.goto("/query/mcp");
		await page.getByRole("tab", { name: "Connect" }).click();

		await expect.poll(() => answered).toBe(true);
		await expect(page.getByText(/Tokens are minted for fleet query agents, in Principals/)).toBeVisible();
		await expect(page.getByRole("link", { name: "Principals" })).toHaveCount(0);
	});
});
