import { readFile } from "node:fs/promises";
import { expect, test } from "./test-fixtures";
import { resetSeededTables, seedDevice, seedDeviceKey } from "./seed";

test.describe("provision device credentials", () => {
	test.beforeEach(async ({ sql }) => {
		await resetSeededTables(sql);
	});

	test("provisioning mints a downloadable age-encrypted key", async ({
		page,
		sql,
	}) => {
		const device = await seedDevice(sql, { role: "machine" });
		await page.goto(`/devices/${device.id}`);
		await page.getByRole("button", { name: "Generate new key" }).click();

		// Name the key so we can find it on the page afterwards.
		await page
			.getByLabel("Key name (optional)")
			.fill("e2e-provisioned");
		await page.getByRole("button", { name: "Provision", exact: true }).click();

		// One-shot result view: the "shown once" warning and a passphrase.
		await expect(page.getByText(/shown once/i)).toBeVisible();
		await expect(
			page.getByRole("button", { name: "Download key file" }),
		).toBeVisible();

		// The download is a standard age file.
		const downloadPromise = page.waitForEvent("download");
		await page.getByRole("button", { name: "Download key file" }).click();
		const download = await downloadPromise;
		expect(download.suggestedFilename()).toMatch(/\.pem\.age$/);
		const path = await download.path();
		const bytes = await readFile(path);
		expect(bytes.subarray(0, 21).toString("ascii")).toBe(
			"age-encryption.org/v1",
		);

		// Closing returns to the device, which now carries the named key.
		await page.getByRole("button", { name: /Done|Close/ }).click();
		await expect(
			page.getByText("e2e-provisioned", { exact: true }),
		).toBeVisible();
	});

	test("generate a new key for an existing device", async ({
		page,
		sql,
	}) => {
		const device = await seedDevice(sql, { role: "releaser" });
		await seedDeviceKey(sql, {
			deviceId: device.id,
			name: "original-key",
			isActive: true,
		});

		await page.goto(`/devices/${device.id}`);
		await page
			.getByRole("button", { name: "Generate new key" })
			.click();
		await page.getByRole("button", { name: "Provision", exact: true }).click();

		const downloadPromise = page.waitForEvent("download");
		await page.getByRole("button", { name: "Download key file" }).click();
		const download = await downloadPromise;
		// The file is named for the principal's kind, a service holding the role.
		expect(download.suggestedFilename()).toMatch(/^canopy-service-.*\.pem\.age$/);

		await page.getByRole("button", { name: /Done|Close/ }).click();

		// The device now has two active keys.
		await expect(page.getByText("Public Keys (2)")).toBeVisible();
	});
});
