import type { Locator, Page } from "@playwright/test";
import { expect, test } from "./test-fixtures";
import {
	resetSeededTables,
	type Sql,
	seedMachineScheduleChain,
	seedServer,
	seedServerBackupCapability,
	seedServerGroup,
	seedServerGroupBackupConfig,
	seedWalArchive,
	seedWalArchivingSwitch,
} from "./seed";

// WAL archiving (BKO): the switch at each layer, the archiving schedule
// editor, and each machine's archives. The fixture raises each session to
// danger, so these drive the controls as an operator in danger mode would.

const SYSID = "7401234567890123456";

function hoursAgo(hours: number) {
	return new Date(Date.now() - hours * 3600_000);
}

/** A group with ready backups and one box advertising tamanu-postgres. */
async function seedGroupWithBox(sql: Sql, name: string) {
	const group = await seedServerGroup(sql, { name });
	await seedServerGroupBackupConfig(sql, { groupId: group.id, status: "ready" });
	const box = await seedServer(sql, { name: `${name}-box`, groupId: group.id });
	await seedServerBackupCapability(sql, { machineId: box.machineId });
	return { group, box };
}

async function choose(page: Page, scope: Locator, label: string, option: string) {
	await scope.getByRole("combobox", { name: label }).click();
	await page.getByRole("option", { name: option }).click();
}

async function switchRows(sql: Sql) {
	return sql.query<{
		group_id: string | null;
		machine_id: string | null;
		enabled: boolean;
	}>(
		`SELECT server_group_id AS group_id, machine_id, enabled
		 FROM wal_archiving_switch ORDER BY id`,
	);
}

async function archivingIntervals(sql: Sql) {
	const rows = await sql.query<{ layer: string; secs: string | null }>(
		`SELECT layer, EXTRACT(EPOCH FROM interval)::bigint::text AS secs
		 FROM backup_archiving_schedules ORDER BY id`,
	);
	return rows.map((r) => `${r.layer}:${r.secs}`);
}

test.describe("WAL archiving", () => {
	test.beforeEach(async ({ sql }) => {
		await resetSeededTables(sql);
	});

	test("the fleet default switches on and back to unset", async ({
		page,
		sql,
	}) => {
		await page.goto("/settings/backup-defaults");
		const section = page.getByTestId("wal-archiving");
		const label = "WAL archiving fleet default";

		await choose(page, section, label, "On");
		await expect.poll(() => switchRows(sql)).toEqual([
			{ group_id: null, machine_id: null, enabled: true },
		]);
		await expect(section).toContainText("admin@localhost");

		await choose(page, section, label, "Not set (off)");
		await expect.poll(() => switchRows(sql)).toEqual([]);
	});

	test("the fleet archiving schedule is weekly until set, and resets to weekly", async ({
		page,
		sql,
	}) => {
		const { group, box } = await seedGroupWithBox(sql, "fleet-sched");
		await seedWalArchive(sql, {
			groupId: group.id,
			machineId: box.machineId,
			systemIdentifier: SYSID,
			state: "archiving",
		});

		await page.goto("/settings/backup-defaults");
		const row = page.getByTestId("archiving-schedule-tamanu-postgres");
		await expect(row).toContainText("Every 168 hours");

		await row
			.getByRole("button", { name: "Edit tamanu-postgres archiving schedule" })
			.click();
		const dialog = page.getByRole("dialog");
		await dialog.getByRole("radio", { name: "Interval" }).check();
		await dialog.getByLabel("Back up every (hours)").fill("24");
		await dialog.getByRole("button", { name: "Save" }).click();
		await expect.poll(() => archivingIntervals(sql)).toEqual(["fleet:86400"]);
		await expect(row).toContainText("Every 24 hours");

		await row
			.getByRole("button", { name: "Edit tamanu-postgres archiving schedule" })
			.click();
		await expect(dialog.getByTestId("schedule-history")).toContainText(
			"admin@localhost",
		);
		await dialog.getByRole("button", { name: "Reset to weekly" }).click();
		await expect.poll(() => archivingIntervals(sql)).toEqual([]);
		await expect(row).toContainText("Every 168 hours");
	});

	test("the group view sets the group and each machine, and shows each archive", async ({
		page,
		sql,
	}) => {
		const { group, box } = await seedGroupWithBox(sql, "wal-group");
		await seedWalArchivingSwitch(sql, { enabled: true });
		await seedWalArchive(sql, {
			groupId: group.id,
			machineId: box.machineId,
			systemIdentifier: SYSID,
			state: "archiving",
			lastArchivedSegment: "000000010000000000000008",
			spans: [
				{
					first: "000000010000000000000001",
					last: "000000010000000000000003",
					landedAt: hoursAgo(5),
				},
				{
					first: "000000010000000000000006",
					last: "000000010000000000000008",
					landedAt: hoursAgo(1),
				},
			],
			gaps: [
				{
					firstMissing: "000000010000000000000004",
					lastMissing: "000000010000000000000005",
					count: 2,
					from: hoursAgo(5),
					to: hoursAgo(1),
				},
			],
		});

		await page.goto(`/fleet/groups/${group.id}/backups`);
		const section = page.getByTestId("wal-archiving");
		const groupLabel = "WAL archiving for this group";
		await expect(
			section.getByRole("combobox", { name: groupLabel }),
		).toContainText("Inherit (on, fleet default)");

		await choose(page, section, groupLabel, "Off");
		await expect
			.poll(async () => (await switchRows(sql)).map((r) => r.group_id))
			.toEqual([null, group.id]);

		const machine = section.getByTestId(`wal-machine-${box.machineId}`);
		const machineLabel = `WAL archiving for ${box.name}`;
		await expect(
			machine.getByRole("combobox", { name: machineLabel }),
		).toContainText("Inherit (off, group setting)");
		await choose(page, machine, machineLabel, "On");
		await expect
			.poll(async () =>
				(await switchRows(sql)).find((r) => r.machine_id === box.machineId),
			)
			.toMatchObject({ enabled: true });

		const archive = machine.getByTestId(`wal-archive-${SYSID}`);
		await expect(archive).toContainText("tamanu-postgres · postgres 17");
		await expect(archive).toContainText("Archiving");
		await expect(archive).toContainText("archived 000000010000000000000008");
		// No base backup yet, so nothing is recoverable, and the gap shows.
		await expect(archive).toContainText("No point yet");
		await expect(archive.getByRole("cell").nth(3)).not.toContainText("None");
		await expect(archive).toContainText("32.0 MiB");
	});

	test("a machine with no cluster able to archive cannot be switched on", async ({
		page,
		sql,
	}) => {
		const { group, box } = await seedGroupWithBox(sql, "wal-refused");
		await seedWalArchive(sql, {
			groupId: group.id,
			machineId: box.machineId,
			systemIdentifier: SYSID,
			state: "not-ready",
			notReadyReason: "wal_level is minimal",
		});

		await page.goto(`/fleet/groups/${group.id}/backups`);
		const machine = page.getByTestId(`wal-machine-${box.machineId}`);
		await expect(machine).toContainText(
			"No postgres cluster on this machine can archive.",
		);
		await expect(machine.getByTestId(`wal-archive-${SYSID}`)).toContainText(
			"wal_level is minimal",
		);
		await machine
			.getByRole("combobox", { name: `WAL archiving for ${box.name}` })
			.click();
		await expect(page.getByRole("option", { name: "On" })).toBeDisabled();
		await page.keyboard.press("Escape");
		expect(await switchRows(sql)).toEqual([]);
	});

	test("the machine page overrides the archiving schedule the machine follows", async ({
		page,
		sql,
	}) => {
		const { group, box } = await seedGroupWithBox(sql, "wal-machine");
		await seedWalArchive(sql, {
			groupId: group.id,
			machineId: box.machineId,
			systemIdentifier: SYSID,
			state: "archiving",
		});
		await seedMachineScheduleChain(sql, {
			machineId: box.machineId,
			chain: "archiving",
		});

		await page.goto(`/fleet/machines/${box.machineId}`);
		await expect(page.getByText("while WAL is archived").first()).toBeVisible();
		const section = page.getByTestId("wal-archiving");
		await expect(section.getByTestId(`wal-archive-${SYSID}`)).toBeVisible();

		const row = section.getByTestId("archiving-schedule-tamanu-postgres");
		await expect(row).toContainText("In use");
		await row
			.getByRole("button", { name: "Edit tamanu-postgres archiving schedule" })
			.click();
		const dialog = page.getByRole("dialog");
		await dialog.getByRole("radio", { name: "Interval" }).check();
		await dialog.getByLabel("Back up every (hours)").fill("12");
		await dialog.getByRole("button", { name: "Save" }).click();
		await expect.poll(() => archivingIntervals(sql)).toEqual(["machine:43200"]);
		await expect(row).toContainText("Every 12 hours");

		await row
			.getByRole("button", { name: "Edit tamanu-postgres archiving schedule" })
			.click();
		await dialog.getByRole("button", { name: "Reset", exact: true }).click();
		await expect.poll(() => archivingIntervals(sql)).toEqual([]);
	});
});
