// Principals, roles, grants and the permission query.
//
// spec: ACC, ACCROL, ACCGRT

import { expect, test } from "./test-fixtures";
import { resetSeededTables, seedDevice } from "./seed";

test.describe("principals", () => {
	test("an administrator creates a service principal, and gives it a role", async ({
		page,
		sql,
	}) => {
		await resetSeededTables(sql);
		await page.goto("/settings/access/principals");

		await page.getByRole("button", { name: "Create principal" }).click();
		await page.getByLabel("Name").fill("nightly-reporter");
		await page.getByRole("button", { name: "Create", exact: true }).click();

		const row = page.getByRole("row", { name: /nightly-reporter/ });
		await expect(row).toBeVisible();
		await row.getByRole("link", { name: "nightly-reporter" }).click();

		await page.getByRole("button", { name: "Add role" }).click();
		const dialog = page.getByRole("dialog");
		await dialog.getByLabel("Role").click();
		await page.getByRole("option", { name: "pm", exact: true }).click();
		await dialog.getByRole("button", { name: "Add", exact: true }).click();

		await expect(
			page.getByRole("table", { name: "Roles" }).getByText("pm", { exact: true }),
		).toBeVisible();
		await expect
			.poll(async () => {
				const rows = await sql.query<{ n: string }>(
					`SELECT count(*)::text AS n FROM holdings h
					 JOIN principals p ON p.id = h.principal_id
					 JOIN roles r ON r.id = h.role_id
					 WHERE p.name = 'nightly-reporter' AND r.name = 'pm'`,
				);
				return rows[0].n;
			})
			.toBe("1");
	});

	test("a name another principal holds is refused, ignoring case", async ({
		page,
		sql,
	}) => {
		await resetSeededTables(sql);
		await page.goto("/settings/access/principals");
		for (const name of ["Reporter", "reporter"]) {
			await page.getByRole("button", { name: "Create principal" }).click();
			await page.getByLabel("Name").fill(name);
			await page.getByRole("button", { name: "Create", exact: true }).click();
			if (name === "Reporter") {
				await expect(page.getByRole("dialog")).toHaveCount(0);
			}
		}
		await expect(page.getByRole("dialog").getByRole("alert")).toBeVisible();
	});

	test("the fleet's machines are held back until asked for", async ({
		page,
		sql,
	}) => {
		await resetSeededTables(sql);
		const machine = await seedDevice(sql, { role: "machine" });
		const service = await seedDevice(sql, { role: "releaser" });
		await page.goto("/settings/access/principals");

		// A service is shown; the machine is counted, not listed.
		await expect(
			page.getByRole("row", { name: `seed-${service.id}` }),
		).toBeVisible();
		await expect(
			page.getByRole("row", { name: `seed-${machine.id}` }),
		).toHaveCount(0);

		const show = page.getByRole("button", { name: /Show 1 machine/ });
		await expect(show).toBeVisible();
		await show.click();

		await expect(
			page.getByRole("row", { name: `seed-${machine.id}` }),
		).toBeVisible();
	});

	test("a suspended principal is marked, and resumes", async ({ page, sql }) => {
		await resetSeededTables(sql);
		const principal = await seedDevice(sql, { role: "releaser" });
		await page.goto(`/settings/access/principals/${principal.id}`);

		await page.getByRole("button", { name: "Suspend", exact: true }).click();
		const dialog = page.getByRole("dialog");
		await dialog.getByLabel("Reason").fill("laptop lost");
		await dialog.getByRole("button", { name: "Suspend", exact: true }).click();

		await expect(page.getByText("Suspended", { exact: true })).toBeVisible();
		await expect(page.getByText(/laptop lost/)).toBeVisible();

		await page.getByRole("button", { name: "Resume" }).click();
		await expect(page.getByText("Suspended", { exact: true })).toHaveCount(0);
	});
});

test.describe("roles", () => {
	test("the seeded roles are listed", async ({ page }) => {
		await page.goto("/settings/access/roles");
		const table = page.getByRole("table", { name: "Roles" });
		for (const name of ["admin", "pm", "everyone"]) {
			await expect(table.getByRole("row", { name })).toBeVisible();
		}
	});

	test("an administrator creates a role and ticks what it allows", async ({
		page,
		sql,
	}) => {
		await page.goto("/settings/access/roles");
		await page.getByRole("button", { name: "Create role" }).click();
		await page.getByLabel("Name").fill("note-taker");
		await page.getByRole("button", { name: "Create", exact: true }).click();

		await expect(page).toHaveURL(/\/settings\/access\/roles\/[0-9a-f-]+$/);
		await page.getByRole("checkbox", { name: "write Notes" }).check();
		await page.getByRole("button", { name: "Save" }).click();

		await expect
			.poll(async () => {
				const rows = await sql.query<{ noun: string; verb: string }>(
					`SELECT noun, verb FROM role_permissions rp
					 JOIN roles r ON r.id = rp.role_id WHERE r.name = 'note-taker'
					 ORDER BY noun, verb`,
				);
				return rows.map((row) => `${row.noun}:${row.verb}`);
			})
			.toContain("notes:write");
	});
});

test.describe("grants", () => {
	test("tailnet grants list the default case last", async ({ page }) => {
		await page.goto("/settings/access/tailnet-grants");
		const rows = page.getByRole("table", { name: "Grants" }).getByRole("row");
		await expect(rows.nth(1)).toBeVisible();
		await expect(
			page.getByRole("table", { name: "Grants" }).getByRole("row", { name: "admin" }),
		).toBeVisible();
		await expect(rows.last()).toHaveAccessibleName("Default case");
	});

	test("machine grants list the default case, giving fleet-machine", async ({
		page,
	}) => {
		await page.goto("/settings/access/machine-grants");
		const row = page
			.getByRole("table", { name: "Grants" })
			.getByRole("row", { name: "Default case" });
		await expect(row).toContainText("fleet-machine");
	});
});

test.describe("query permissions", () => {
	test("lists who can write a noun, with the role it comes through", async ({
		page,
		sql,
	}) => {
		await resetSeededTables(sql);
		const principal = await seedDevice(sql, { role: "releaser" });
		await sql.query(
			`INSERT INTO holdings (principal_id, role_id, reason, given_by)
			 SELECT $1::uuid, id, 'seed', 'seed' FROM roles WHERE name = 'admin'`,
			[principal.id],
		);
		await page.goto("/settings/access/query");

		const holder = page
			.getByRole("table", { name: "Who can" })
			.getByRole("row", { name: `seed-${principal.id}` });
		await expect(holder).toBeVisible();
		await expect(holder).toContainText("admin");
	});
});
