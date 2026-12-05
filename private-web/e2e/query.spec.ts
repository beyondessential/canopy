// The Query section: where it sits in the sidebar, what it holds, and its
// overview of the interfaces Canopy can be queried through.
//
// Spec: `.workhorse/specs/private-server/query.md` (id `QRY`).

import type { Page } from "@playwright/test";
import { expect, test } from "./test-fixtures";
import { sidebar, sidebarLink } from "./nav";

/** The internet-facing address the e2e stack is configured with. */
const PUBLIC_URL = "https://api.e2e.invalid";

const queryPages = (page: Page) =>
	sidebar(page).getByRole("group", { name: "Query pages" });

const rowOf = (page: Page, name: string) =>
	page.getByRole("row").filter({ has: page.getByRole("cell", { name: new RegExp(`^${name}`) }) });

/** Answer the question of where the internet-facing address is as an instance
 * with none configured would. */
async function withoutPublicUrl(page: Page) {
	await page.route("**/api/commons/public_url", (route) =>
		route.fulfill({ json: null }),
	);
}

test.describe("query section", () => {
	test("sits after Settings and lands on its overview, and holds SQL, MCP and both API docs", async ({
		page,
	}) => {
		await page.goto("/status");

		const sections = await sidebar(page)
			.getByRole("link")
			.allTextContents();
		expect(sections.indexOf("Query")).toBe(sections.indexOf("Settings") + 1);

		await sidebarLink(page, "Query").click();
		await expect(page).toHaveURL(/\/query$/);
		await expect(
			page.getByRole("heading", { level: 1, name: "Query" }),
		).toBeVisible();
		// The heading stands for the overview, which has no entry of its own.
		await expect(sidebarLink(page, "Query")).toHaveAttribute(
			"aria-current",
			"page",
		);

		const entries = queryPages(page).getByRole("link");
		await expect(entries).toHaveText(["SQL", "MCP", /^API\s*$/, /^Public API\s*$/]);
		const api = entries.nth(2);
		await expect(api).toHaveAttribute("href", "/api/docs");
		await expect(api).toHaveAttribute("target", "_blank");
		const publicApi = entries.nth(3);
		await expect(publicApi).toHaveAttribute("href", `${PUBLIC_URL}/api/docs`);
		await expect(publicApi).toHaveAttribute("target", "_blank");
	});

	test("leaves the public API docs out without an internet-facing address", async ({
		page,
	}) => {
		await withoutPublicUrl(page);
		await page.goto("/query");

		await expect(queryPages(page).getByRole("link")).toHaveText([
			"SQL",
			"MCP",
			/^API\s*$/,
		]);
	});

	test("leaves SQL out where Canopy has no read-only database connection", async ({
		page,
	}) => {
		await page.route("**/api/sql/is_sql_available", (route) =>
			route.fulfill({ json: false }),
		);
		await page.goto("/query");

		await expect(queryPages(page).getByRole("link", { name: "MCP" })).toBeVisible();
		await expect(queryPages(page).getByRole("link", { name: "SQL" })).toHaveCount(0);
		await expect(rowOf(page, "MCP")).toBeVisible();
		await expect(rowOf(page, "SQL")).toHaveCount(0);
	});

	test("the old SQL address opens the playground in its new place", async ({
		page,
	}) => {
		await page.goto("/sql");
		await expect(page).toHaveURL(/\/query\/sql$/);
		await expect(
			page.getByRole("heading", { name: "SQL playground" }),
		).toBeVisible();
	});
});

test.describe("query overview", () => {
	test("lists each interface with its addresses, credentials and page", async ({
		page,
		baseURL,
	}) => {
		await page.goto("/query");

		const operator = rowOf(page, "Operator API");
		await expect(operator).toContainText(`${baseURL}/api`);
		await expect(operator).toContainText("Tailnet login");
		await expect(operator.getByRole("link", { name: "API docs" })).toHaveAttribute(
			"href",
			"/api/docs",
		);

		const sql = rowOf(page, "SQL");
		await expect(sql).toContainText("In this interface");
		await sql.getByRole("link", { name: "SQL" }).click();
		await expect(page).toHaveURL(/\/query\/sql$/);
		await page.goBack();

		const mcp = rowOf(page, "MCP");
		await expect(mcp).toContainText(`${baseURL}/api/mcp`);
		await expect(mcp).toContainText(`${PUBLIC_URL}/mcp`);
		await expect(mcp).toContainText("Bearer token of a fleet query agent");
		await expect(mcp.getByRole("link", { name: "MCP" })).toHaveAttribute(
			"href",
			"/query/mcp",
		);

		const device = rowOf(page, "Device API");
		await expect(device).toContainText(PUBLIC_URL);
		await expect(device).toContainText("On the tailnet");
		await expect(device).toContainText("Enrolled key, by mutual TLS");
		await expect(
			device.getByRole("link", { name: "Public API docs" }),
		).toHaveAttribute("href", `${PUBLIC_URL}/api/docs`);
	});

	test("gives only the tailnet addresses without an internet-facing address", async ({
		page,
		baseURL,
	}) => {
		await withoutPublicUrl(page);
		await page.goto("/query");

		const mcp = rowOf(page, "MCP");
		await expect(mcp).toContainText(`${baseURL}/api/mcp`);
		await expect(mcp).not.toContainText(PUBLIC_URL);

		const device = rowOf(page, "Device API");
		await expect(device).toContainText("On the tailnet");
		await expect(device).not.toContainText(PUBLIC_URL);
		await expect(device.getByRole("link")).toHaveCount(0);
	});
});
