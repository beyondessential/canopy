import { createHash } from "node:crypto";
import type { Sql } from "./seed";
import {
	resetSeededTables,
	seedApplicationReport,
	seedDevice,
	seedReportingSchemaBuild,
	seedRestoreConsumerCapability,
	seedRestoreReplica,
	seedServer,
	seedServerGroup,
	seedUpgradePlan,
	seedVersion,
} from "./seed";
import { expect, test } from "./test-fixtures";

/// A consumer that advertises a schema-building intent, declared against the
/// group and marked by an operator as publishing its schema. That mark is what
/// brings the group's pairs into being: canopy owes a schema only where an
/// operator has put something there to build one.
///
/// spec: RPT#pairs
async function declareBuilder(sql: Sql, groupId: string): Promise<string> {
	const consumer = await seedDevice(sql, { role: "backup-restore" });
	await seedRestoreConsumerCapability(sql, {
		deviceId: consumer.id,
		intents: [
			{
				intent: "reporting-schema",
				semantics: ["check", "once", "migrate", "reporting-schema"],
			},
		],
	});
	await seedRestoreReplica(sql, {
		consumerDeviceId: consumer.id,
		groupId,
		intent: "reporting-schema",
		name: "kamaka-schemas",
		publishesSchemas: true,
	});
	return consumer.id;
}

/// How a group's reporting-schema pairs are presented, and how an operator asks
/// for one to be built.
///
/// spec: RPT
test.describe("reporting schemas", () => {
	test.beforeEach(async ({ sql }) => {
		await resetSeededTables(sql);
	});

	/// One pair per version the group's Tamanu applications report running. A
	/// facility mid-rollout is on a different version from its central, so both
	/// are pairs: a schema follows the version rather than the application.
	///
	/// spec: RPT#pairs
	test("a group shows a pair per version its applications run", async ({
		page,
		sql,
	}) => {
		await seedVersion(sql, { major: 2, minor: 59, patch: 0, status: "published" });
		await seedVersion(sql, { major: 2, minor: 60, patch: 0, status: "published" });
		const group = await seedServerGroup(sql, { name: "kamaka" });
		await declareBuilder(sql, group.id);

		const central = await seedServer(sql, {
			name: "central",
			groupId: group.id,
			type: "tamanu-central",
		});
		const facility = await seedServer(sql, {
			name: "facility",
			groupId: group.id,
			type: "tamanu-facility",
		});
		await seedApplicationReport(sql, {
			applicationId: central.id,
			version: "2.60.0",
		});
		await seedApplicationReport(sql, {
			applicationId: facility.id,
			version: "2.59.0",
		});

		await page.goto(`/groups/${group.id}`);

		const section = page.getByTestId("reporting-schemas");
		await expect(section).toBeVisible();
		await expect(
			section.getByRole("heading", { level: 2, name: "Reporting schemas" }),
		).toBeVisible();
		await expect(section.getByTestId("reporting-schema-row")).toHaveCount(2);
		await expect(section.getByText("2.59.0")).toBeVisible();
		await expect(section.getByText("2.60.0")).toBeVisible();

		// Nothing has been built yet, so both are awaiting one.
		await expect(section.getByText("Awaiting build")).toHaveCount(2);

		// A version string alone does not say which servers the row covers, and
		// the group page carries no running version anywhere else.
		const older = section
			.getByTestId("reporting-schema-row")
			.filter({ hasText: "2.59.0" });
		await expect(older.getByText("1 application")).toBeVisible();
		await older.getByText("1 application").hover();
		await expect(page.getByRole("tooltip")).toHaveText("facility");
	});

	/// An operator asking for a build is what reinstates a pair, so the ask has
	/// to be visible once made.
	///
	/// spec: RPT#pairs
	test("asking for a build records the ask", async ({ page, sql }) => {
		const version = await seedVersion(sql, {
			major: 2,
			minor: 60,
			patch: 0,
			status: "published",
		});
		const group = await seedServerGroup(sql, { name: "kamaka" });
		const consumer = await declareBuilder(sql, group.id);
		const central = await seedServer(sql, {
			name: "central",
			groupId: group.id,
			type: "tamanu-central",
		});
		await seedApplicationReport(sql, {
			applicationId: central.id,
			version: "2.60.0",
		});
		await seedReportingSchemaBuild(sql, {
			consumerDeviceId: consumer,
			groupId: group.id,
			machineId: central.machineId,
			applicationId: central.id,
			versionId: version.id,
			built: false,
			error: "views did not compile",
		});

		await page.goto(`/groups/${group.id}`);

		const section = page.getByTestId("reporting-schemas");
		await section.getByRole("button", { name: "Build again" }).click();

		await expect(section.getByText("Build asked for")).toBeVisible();

		const asks = await sql.query("SELECT requested_by FROM reporting_schema_requests");
		expect(asks).toHaveLength(1);
	});

	/// A group nothing builds schemas for is owed none, so it shows no pairs
	/// even where its applications report published versions. Listing them
	/// would offer an operator a build nothing will pick up, and a row stuck on
	/// "Awaiting build" reads as a backlog rather than as an absent builder.
	///
	/// spec: RPT#pairs
	test("a group with no builder declared shows no section", async ({
		page,
		sql,
	}) => {
		await seedVersion(sql, { major: 2, minor: 60, patch: 0, status: "published" });
		const group = await seedServerGroup(sql, { name: "drifting" });
		const central = await seedServer(sql, {
			name: "central",
			groupId: group.id,
			type: "tamanu-central",
		});
		await seedApplicationReport(sql, {
			applicationId: central.id,
			version: "2.60.0",
		});

		const answered = page.waitForResponse("**/reporting_schemas/for_group**");
		await page.goto(`/groups/${group.id}`);
		await answered;

		await expect(page.getByTestId("reporting-schemas")).toHaveCount(0);
	});

	/// A group is owed a schema for where it is going as well as where it is:
	/// the version its open plan moves it to is a pair before anything runs it,
	/// so the schema is there when the upgrade lands rather than being built
	/// after it.
	///
	/// spec: RPT#pairs
	test("an open upgrade plan contributes a pair", async ({ page, sql }) => {
		await seedVersion(sql, { major: 2, minor: 59, patch: 0, status: "published" });
		const target = await seedVersion(sql, {
			major: 2,
			minor: 60,
			patch: 0,
			status: "published",
		});
		const group = await seedServerGroup(sql, { name: "kamaka" });
		await declareBuilder(sql, group.id);

		const central = await seedServer(sql, {
			name: "central",
			groupId: group.id,
			type: "tamanu-central",
		});
		await seedApplicationReport(sql, {
			applicationId: central.id,
			version: "2.59.0",
		});
		await seedUpgradePlan(sql, {
			groupId: group.id,
			targetVersionId: target.id,
			plannedFor: "2026-12-01",
		});

		await page.goto(`/groups/${group.id}`);

		const section = page.getByTestId("reporting-schemas");
		await expect(section.getByTestId("reporting-schema-row")).toHaveCount(2);
		await expect(section.getByText("2.59.0")).toBeVisible();
		await expect(section.getByText("2.60.0")).toBeVisible();
	});

	/// A built pair and a failed one read differently on the screen, and the
	/// failed one carries the builder's own description, which is the only
	/// place an operator can read why it failed.
	///
	/// spec: RPT#presentation
	test("a built pair and a failed one read differently", async ({
		page,
		sql,
	}) => {
		const built = await seedVersion(sql, {
			major: 2,
			minor: 59,
			patch: 0,
			status: "published",
		});
		const failed = await seedVersion(sql, {
			major: 2,
			minor: 60,
			patch: 0,
			status: "published",
		});
		const group = await seedServerGroup(sql, { name: "kamaka" });
		const consumer = await declareBuilder(sql, group.id);

		const central = await seedServer(sql, {
			name: "central",
			groupId: group.id,
			type: "tamanu-central",
		});
		const facility = await seedServer(sql, {
			name: "facility",
			groupId: group.id,
			type: "tamanu-facility",
		});
		await seedApplicationReport(sql, {
			applicationId: central.id,
			version: "2.60.0",
		});
		await seedApplicationReport(sql, {
			applicationId: facility.id,
			version: "2.59.0",
		});

		await seedReportingSchemaBuild(sql, {
			consumerDeviceId: consumer,
			groupId: group.id,
			machineId: central.machineId,
			applicationId: central.id,
			versionId: built.id,
			built: true,
		});
		await seedReportingSchemaBuild(sql, {
			consumerDeviceId: consumer,
			groupId: group.id,
			machineId: central.machineId,
			applicationId: central.id,
			versionId: failed.id,
			built: false,
			error: "views did not compile",
		});

		await page.goto(`/groups/${group.id}`);

		const section = page.getByTestId("reporting-schemas");
		await expect(section.getByText("Built", { exact: true })).toBeVisible();
		await expect(section.getByText("Failed", { exact: true })).toBeVisible();
		await expect(
			section.getByText("Awaiting build", { exact: true }),
		).toHaveCount(0);

		// The description is only reachable by hovering the chip, which is the
		// whole of an operator's access to why the build failed.
		await section.getByText("Failed", { exact: true }).hover();
		await expect(page.getByText("views did not compile")).toBeVisible();

		// A settled pair offers a rebuild rather than a first build.
		await expect(
			section.getByRole("button", { name: "Build again" }),
		).toHaveCount(2);
	});

	/// An operator downloads the SQL a pair published and, where the build
	/// registered them, the reports beside it to import by hand.
	///
	/// spec: RPT#alerting
	test("a built pair offers its SQL and its reports for download", async ({
		page,
		sql,
	}) => {
		const withReports = await seedVersion(sql, {
			major: 2,
			minor: 60,
			patch: 0,
			status: "published",
		});
		const schemaOnly = await seedVersion(sql, {
			major: 2,
			minor: 59,
			patch: 0,
			status: "published",
		});
		const group = await seedServerGroup(sql, { name: "kamaka" });
		const consumer = await declareBuilder(sql, group.id);

		const central = await seedServer(sql, {
			name: "central",
			groupId: group.id,
			type: "tamanu-central",
		});
		const facility = await seedServer(sql, {
			name: "facility",
			groupId: group.id,
			type: "tamanu-facility",
		});
		await seedApplicationReport(sql, {
			applicationId: central.id,
			version: "2.60.0",
		});
		await seedApplicationReport(sql, {
			applicationId: facility.id,
			version: "2.59.0",
		});

		// Uploaded rather than seeded, so the bytes are held and the link
		// downloads them.
		const held = async (versionId: string, artifactType: string) => {
			const bytes = Buffer.from(`${artifactType} ${versionId}`);
			const digest = `sha256-${createHash("sha256").update(bytes).digest("base64")}`;
			const uploaded = await page.request.post("/api/versions/upload_artifact", {
				headers: { "x-canopy-upload": "1" },
				params: {
					version_id: versionId,
					artifact_type: artifactType,
					platform: "any",
					group_id: group.id,
					rank: "production",
					digest,
				},
				data: bytes,
			});
			expect(uploaded.ok()).toBe(true);
			return ((await uploaded.json()) as { id: string }).id;
		};
		const reports = await held(withReports.id, "reports");
		const schema = await held(withReports.id, "reporting-schema");
		const olderSchema = await held(schemaOnly.id, "reporting-schema");

		await seedReportingSchemaBuild(sql, {
			consumerDeviceId: consumer,
			groupId: group.id,
			machineId: central.machineId,
			applicationId: central.id,
			versionId: withReports.id,
			artifactIds: [reports, schema],
		});
		await seedReportingSchemaBuild(sql, {
			consumerDeviceId: consumer,
			groupId: group.id,
			machineId: central.machineId,
			applicationId: central.id,
			versionId: schemaOnly.id,
			artifactIds: [olderSchema],
		});

		await page.goto(`/groups/${group.id}`);

		const section = page.getByTestId("reporting-schemas");
		const row = (version: string) =>
			section.getByTestId("reporting-schema-row").filter({ hasText: version });

		await expect(row("2.60.0").getByRole("link", { name: "SQL" })).toHaveAttribute(
			"href",
			`/api/versions/download_artifact?artifact_id=${schema}`,
		);
		const link = row("2.60.0").getByRole("link", { name: "Reports" });
		await expect(link).toHaveAttribute(
			"href",
			`/api/versions/download_artifact?artifact_id=${reports}`,
		);

		const download = page.waitForEvent("download");
		await link.click();
		expect((await download).suggestedFilename()).toBe(
			"kamaka-production-2.60.0-reports.zip",
		);

		await expect(row("2.59.0").getByRole("link", { name: "SQL" })).toBeVisible();
		await expect(
			row("2.59.0").getByRole("link", { name: "Reports" }),
		).toHaveCount(0);
	});
});
