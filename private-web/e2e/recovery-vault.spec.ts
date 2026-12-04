import { resetSeededTables, seedRecoveryVaultWrite } from "./seed";
import { expect, test } from "./test-fixtures";

// The fixture configures CANOPY_RECOVERY_VAULT_KEYS with a throwaway
// post-quantum age public key (from scripts/fake-deps.env), so the recovery
// vault page reports as configured. The full decrypt round-trip (correct
// answer → recorded verification) is covered by the Rust endpoint tests; here
// we exercise the page, the challenge issuance, and the wrong-answer rejection.
const RECIPIENT_HEAD = "age1pq1juumnufvp3mek";
const RECIPIENT_TAIL = "5czw55md2a5x8u5jeg7e";

test.describe("Recovery vault ceremony", () => {
	test("shows status, lists the recipient, and runs a challenge", async ({
		page,
	}) => {
		await page.goto("/settings/recovery");

		await expect(
			page.getByRole("heading", { name: /recovery vault/i }),
		).toBeVisible();
		// Never verified yet → due.
		await expect(page.getByText("Verification due")).toBeVisible();
		// The configured recipient is listed by its ends, as post-quantum.
		await expect(page.getByText("Post-quantum")).toBeVisible();
		await expect(
			page.getByText(`${RECIPIENT_HEAD}…${RECIPIENT_TAIL}`),
		).toBeVisible();
		await expect(
			page.getByRole("button", { name: "Copy recipient" }),
		).toBeVisible();

		// Issue a challenge → the download button appears.
		await page.getByRole("button", { name: /issue challenge/i }).click();
		await expect(
			page.getByRole("button", { name: /download challenge/i }),
		).toBeVisible();

		// A wrong answer is rejected.
		await page.getByLabel("Decrypted answer").fill("not-the-nonce");
		await page.getByRole("button", { name: /submit answer/i }).click();
		await expect(page.getByText(/does not match/i)).toBeVisible();
	});

	test("shows the last vault write, and 'never' before the first", async ({
		page,
		sql,
	}) => {
		await resetSeededTables(sql);

		await page.goto("/settings/recovery");
		await expect(page.getByText(/last vault write:\s*never/i)).toBeVisible();

		await seedRecoveryVaultWrite(sql, { bytes: 2048, writtenAgoSecs: 3600 });
		await page.reload();
		await expect(page.getByText(/last vault write:/i)).toContainText(
			"1h ago (2,048 bytes)",
		);
	});
});
