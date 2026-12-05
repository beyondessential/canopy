import { expect, test } from "./test-fixtures";
import { asLevel } from "./access";
import { sidebar } from "./nav";

test.describe("sql page", () => {
	test("loads with the page chrome and a query box", async ({ page }) => {
		await page.goto("/query/sql");
		await expect(
			page.getByRole("heading", { name: "SQL playground" }),
		).toBeVisible();
		await expect(page.locator(".cm-editor")).toBeVisible();
		await expect(page.getByRole("button", { name: "Run" })).toBeDisabled();
	});

	test("Run is enabled when the query is non-empty", async ({ page }) => {
		await page.goto("/query/sql");
		await page.locator(".cm-content").click();
		await page.keyboard.type("SELECT 1");
		await expect(page.getByRole("button", { name: "Run" })).toBeEnabled();
	});

	// spec: QRY#placement, QRY#sql-playground
	test("is kept from a caller without Read on the SQL playground", async ({
		page,
	}) => {
		await asLevel(page, "all");
		let asked = false;
		await page.route(
			"**/api/sql/{execute_query,get_last_user_query,get_query_history}",
			async (route) => {
				asked = true;
				await route.continue();
			},
		);

		await page.goto("/query");
		const queryPages = sidebar(page).getByRole("group", { name: "Query pages" });
		await expect(queryPages.getByRole("link", { name: "MCP" })).toBeVisible();
		await expect(queryPages.getByRole("link", { name: "SQL" })).toHaveCount(0);
		await expect(
			page.getByRole("row").filter({ hasText: "Read-only queries" }),
		).toHaveCount(0);

		await page.goto("/query/sql");
		await expect(page.getByText("There's no page here.")).toBeVisible();
		await expect(page.locator(".cm-editor")).toHaveCount(0);
		expect(asked).toBe(false);
	});
});
