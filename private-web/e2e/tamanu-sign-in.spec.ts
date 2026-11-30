// Signing in to a Tamanu through Canopy. spec: TSI
//
// The e2e stack's signing keys sit in a key service it cannot reach, so the
// specs answer the issuing call themselves; issuance is covered by the API's
// own tests.

import type { Page } from "@playwright/test";
import {
	resetSeededTables,
	seedApplicationReport,
	seedDevice,
	seedDeviceKey,
	seedServer,
	seedServerGroup,
} from "./seed";
import { expect, test } from "./test-fixtures";

const DEV_MODE_KEY = "canopy:dev:tamanu-sign-in";

/** A production Tamanu facility on a box that has authenticated with its key,
 * declared or not as accepting sign-in tokens. */
async function seedTarget(
	sql: Parameters<typeof seedServerGroup>[0],
	group: string,
	declared: boolean,
) {
	const { id: groupId } = await seedServerGroup(sql, { name: group });
	return seedFacility(sql, groupId, group, declared);
}

/** {@link seedTarget}'s facility, in a group already seeded. */
async function seedFacility(
	sql: Parameters<typeof seedServerGroup>[0],
	groupId: string,
	name: string,
	declared: boolean,
) {
	const device = await seedDevice(sql, { tailscaleNodeName: `${name.toLowerCase()}.tail.ts.net` });
	await seedDeviceKey(sql, { deviceId: device.id, authenticated: true });
	const app = await seedServer(sql, {
		groupId,
		rank: "production",
		type: "tamanu-facility",
		name: `${name} Hospital`,
		host: `https://${name.toLowerCase()}.e2e.invalid`,
		deviceId: device.id,
		reportedKey: "facility",
	});
	await seedApplicationReport(sql, {
		applicationId: app.id,
		source: "agent",
		capabilities: declared ? ["tamanu-sign-in"] : [],
	});
	return app;
}

/** Answer the level probe, so a test can browse below the PM level. */
function asLevel(page: Page, level: "admin" | "pm" | "all") {
	return page.route("**/api/commons/current_user_level", (route) => route.fulfill({ json: level }));
}

const signIn = (page: Page, group: string) =>
	page.getByRole("table", { name: `${group} Tamanu` }).getByRole("button", { name: "Sign in" });

/** Answer the issuing call with a sign-in address, and the Tamanu at it with a
 * page of its own, recording what was asked for. */
async function answerIssue(page: Page, url: string) {
	const asked: unknown[] = [];
	await page.route("**/api/tamanu_sign_in/issue", async (route) => {
		asked.push(route.request().postDataJSON());
		await route.fulfill({ json: { url, expires_at: new Date().toISOString() } });
	});
	await page.context().route(`${new URL(url).origin}/**`, (route) =>
		route.fulfill({ contentType: "text/html", body: "<title>Tamanu</title>" }),
	);
	return asked;
}

test.describe("signing in to Tamanu", () => {
	test.beforeEach(async ({ sql }) => {
		await resetSeededTables(sql);
	});

	test("the projects view offers sign-in beside each address of a Tamanu that accepts it", async ({
		page,
		sql,
	}) => {
		await seedTarget(sql, "Declared", true);
		await seedTarget(sql, "Quiet", false);
		await page.goto("/fleet/pm");

		await expect(signIn(page, "Declared")).toHaveCount(2);
		await expect(signIn(page, "Quiet")).toHaveCount(0);
	});

	test("sign-in sits in front of each address, and the addresses in a column line up", async ({
		page,
		sql,
	}) => {
		const { id: groupId } = await seedServerGroup(sql, { name: "Mixed" });
		await seedFacility(sql, groupId, "Declared", true);
		await seedFacility(sql, groupId, "Quiet", false);
		await page.goto("/fleet/pm");

		const table = page.getByRole("table", { name: "Mixed Tamanu" });
		const declared = table.getByRole("link", { name: "declared.e2e.invalid" });
		const quiet = table.getByRole("link", { name: "quiet.e2e.invalid" });
		const button = (await table.getByRole("button", { name: "Sign in" }).first().boundingBox())!;
		const declaredAt = (await declared.boundingBox())!;
		expect(button.x).toBeLessThan(declaredAt.x);
		expect((await quiet.boundingBox())!.x).toBeCloseTo(declaredAt.x, 0);
	});

	test("a browser set for testing offers it where no source declares it", async ({
		page,
		sql,
	}) => {
		await seedTarget(sql, "Quiet", false);
		await page.addInitScript((key) => localStorage.setItem(key, "1"), DEV_MODE_KEY);
		await page.goto("/fleet/pm");

		await expect(signIn(page, "Quiet")).toHaveCount(2);
	});

	test("choosing sign-in opens the Tamanu's sign-in address in a new tab", async ({
		page,
		sql,
	}) => {
		const app = await seedTarget(sql, "Declared", true);
		const url = "https://declared.e2e.invalid/login?token=sealed";
		const asked = await answerIssue(page, url);
		await page.goto("/fleet/pm");

		const opened = page.waitForEvent("popup");
		await signIn(page, "Declared").first().click();
		const tab = await opened;
		await expect(tab).toHaveURL(url);
		expect(asked).toEqual([{ application_id: app.id, address: "public" }]);
	});

	test("a refusal is said where sign-in was chosen, and no tab stays open", async ({
		page,
		sql,
	}) => {
		await seedTarget(sql, "Declared", true);
		await page.route("**/api/tamanu_sign_in/issue", (route) =>
			route.fulfill({
				status: 409,
				json: { title: "Declared Hospital has no tailnet address", type: "/errors/conflict" },
			}),
		);
		await page.goto("/fleet/pm");

		const opened = page.waitForEvent("popup");
		await signIn(page, "Declared").last().click();
		const tab = await opened;
		await expect
			.poll(() => tab.isClosed(), { message: "the tab opened for it is closed" })
			.toBe(true);
		await expect(
			page.getByRole("table", { name: "Declared Tamanu" }).getByRole("alert"),
		).toHaveText(
			"Declared Hospital has no tailnet address",
		);
	});

	test("with pop-ups blocked, sign-in says so and issues nothing", async ({ page, sql }) => {
		await seedTarget(sql, "Declared", true);
		const asked = await answerIssue(page, "https://declared.e2e.invalid/login?token=sealed");
		await page.addInitScript(() => {
			window.open = () => null;
		});
		await page.goto("/fleet/pm");

		await signIn(page, "Declared").first().click();
		await expect(
			page.getByRole("table", { name: "Declared Tamanu" }).getByRole("alert"),
		).toHaveText("Allow pop-ups to sign in");
		expect(asked).toEqual([]);
	});

	test("a caller below the PM level is offered no sign-in, who could not be issued one", async ({
		page,
		sql,
	}) => {
		const app = await seedTarget(sql, "Declared", true);
		await asLevel(page, "all");
		await page.goto("/fleet/pm");

		await expect(page.getByRole("table", { name: "Declared Tamanu" })).toBeVisible();
		await expect(signIn(page, "Declared")).toHaveCount(0);

		await page.goto(`/fleet/applications/${app.id}`);
		await expect(page.getByLabel("Open", { exact: true })).toBeVisible();
		await expect(page.getByRole("button", { name: "Sign in" })).toHaveCount(0);
	});

	test("an application's page offers sign-in beside its link", async ({ page, sql }) => {
		const declared = await seedTarget(sql, "Declared", true);
		const quiet = await seedTarget(sql, "Quiet", false);

		await page.goto(`/fleet/applications/${declared.id}`);
		await expect(page.getByRole("button", { name: "Sign in" })).toBeVisible();

		await page.goto(`/fleet/applications/${quiet.id}`);
		await expect(page.getByLabel("Open", { exact: true })).toBeVisible();
		await expect(page.getByRole("button", { name: "Sign in" })).toHaveCount(0);
	});
});
