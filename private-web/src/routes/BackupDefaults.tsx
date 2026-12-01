import {
	Alert,
	Box,
	Button,
	Divider,
	FormControlLabel,
	LinearProgress,
	Paper,
	Stack,
	Switch,
	TextField,
	Typography,
} from "@mui/material";
import { useState } from "react";
import { useApi, useApiAction } from "../api";
import {
	ScheduleEditor,
	ScheduleHistory,
	useScheduleState,
} from "../components/BackupSchedule";
import { GradedAction } from "../components/GradedAction";
import { FleetWalArchiving } from "../components/WalArchiving";
import { usePageTitle } from "../hooks/usePageTitle";
import type { TypeDefaultView } from "../types";

type Retention = {
	keep_latest: number;
	keep_daily: number;
	keep_weekly: number;
	keep_monthly: number;
	keep_annual: number;
};

type TypeDefault = TypeDefaultView;

const FLOOR_RETENTION: Retention = {
	keep_latest: 1,
	keep_daily: 7,
	keep_weekly: 4,
	keep_monthly: 6,
	keep_annual: 0,
};

const RETENTION_FIELDS: Array<{ key: keyof Retention; label: string; floor?: number }> = [
	{ key: "keep_latest", label: "Latest" },
	{ key: "keep_daily", label: "Daily", floor: 7 },
	{ key: "keep_weekly", label: "Weekly", floor: 4 },
	{ key: "keep_monthly", label: "Monthly", floor: 6 },
	{ key: "keep_annual", label: "Annual" },
];

/// A blank default to seed the "add a type" editor: scheduled every 6h with the
/// retention floor, matching the seeded `tamanu-postgres` default.
const BLANK_DEFAULT: TypeDefault = {
	type: "",
	default_schedule: { kind: "interval", seconds: 6 * 3600 },
	default_retention: FLOOR_RETENTION,
	auto_enable: false,
	allow_below_floor: false,
};

/// Canopy-wide per-type backup defaults (`backup_type_defaults`): the schedule +
/// retention each group inherits for a type unless it sets a per-group override.
export default function BackupDefaults() {
	usePageTitle("Backup defaults");
	const defaults = useApi("backups", "type_defaults");
	// Remounts the "add" editor to a blank state after a successful add.
	const [addNonce, setAddNonce] = useState(0);

	if (defaults.status === "loading" || defaults.status === "idle") {
		return <LinearProgress />;
	}
	if (defaults.status === "error") {
		return <Alert severity="error">{defaults.error.message}</Alert>;
	}

	const existingTypes = defaults.data.map((d) => d.type);

	return (
		<Stack spacing={3}>
			<Typography variant="body2" color="text.secondary">
				The canopy-wide default schedule and retention for each backup type.
				Groups inherit these; per-group overrides are set on a group's backup
				page.
			</Typography>
			{defaults.data.length === 0 ? (
				<Alert severity="info">No backup type defaults configured.</Alert>
			) : (
				defaults.data.map((d) => (
					<TypeDefaultEditor
						key={d.type}
						value={d as TypeDefault}
						onSaved={defaults.reload}
					/>
				))
			)}
			<FleetWalArchiving />
			<Divider />
			<Typography variant="subtitle2">Add a backup type</Typography>
			<TypeDefaultEditor
				key={addNonce}
				creating
				existingTypes={existingTypes}
				value={BLANK_DEFAULT}
				onSaved={() => {
					setAddNonce((n) => n + 1);
					defaults.reload();
				}}
			/>
		</Stack>
	);
}

function TypeDefaultEditor({
	value,
	creating = false,
	existingTypes = [],
	onSaved,
}: {
	value: TypeDefault;
	/// When set, the type name is editable and the action creates a new default.
	creating?: boolean;
	/// Types that already have a default — blocks creating a duplicate.
	existingTypes?: string[];
	onSaved: () => void;
}) {
	const save = useApiAction("backups", "set_type_default");
	const [typeName, setTypeName] = useState(value.type);
	const [autoEnable, setAutoEnable] = useState(value.auto_enable);
	const [retention, setRetention] = useState<Retention>(
		value.default_retention ?? FLOOR_RETENTION,
	);
	const [allowBelowFloor, setAllowBelowFloor] = useState(
		value.allow_below_floor,
	);

	const trimmedType = typeName.trim();
	const duplicate = creating && existingTypes.includes(trimmedType);
	const schedule = useScheduleState(value.default_schedule, {
		type: creating ? trimmedType : value.type,
	});
	// Bumped after a save so the history beside the editor refetches.
	const [savedNonce, setSavedNonce] = useState(0);

	const floorError = allowBelowFloor
		? []
		: RETENTION_FIELDS.filter(
				(f) => f.floor != null && retention[f.key] < f.floor,
			).map((f) => `${f.label} must be ≥ ${f.floor}`);

	const canSave =
		!save.pending &&
		schedule.schedule != null &&
		floorError.length === 0 &&
		(!creating || (trimmedType !== "" && !duplicate));

	const onSave = async () => {
		if (!schedule.schedule) return;
		try {
			await save.call({
				type: creating ? trimmedType : value.type,
				default_schedule: schedule.schedule,
				default_retention: retention,
				auto_enable: autoEnable,
				allow_below_floor: allowBelowFloor,
			});
		} catch {
			/* surfaced via save.error */
			return;
		}
		setSavedNonce((n) => n + 1);
		onSaved();
	};

	return (
		<Paper
			variant="outlined"
			sx={{ p: 2 }}
			data-testid={creating ? "type-default-new" : `type-default-${value.type}`}
		>
			<Stack spacing={1.5}>
				{creating ? (
					<TextField
						label="Backup type"
						size="small"
						value={typeName}
						onChange={(e) => setTypeName(e.target.value)}
						disabled={save.pending}
						error={duplicate}
						helperText={
							duplicate
								? "A default for this type already exists"
								: "The type name bestool advertises, e.g. tamanu-postgres"
						}
						sx={{ width: 360 }}
					/>
				) : (
					<Typography sx={{ fontFamily: "monospace" }}>{value.type}</Typography>
				)}
				<ScheduleEditor state={schedule} disabled={save.pending} />
				{!creating && (
					<ScheduleHistory
						layer="fleet"
						type={value.type}
						reloadKey={savedNonce}
					/>
				)}
				<Stack direction={{ xs: "column", md: "row" }} spacing={1}>
					{RETENTION_FIELDS.map((f) => (
						<TextField
							key={f.key}
							label={f.label}
							type="number"
							size="small"
							value={retention[f.key]}
							onChange={(e) =>
								setRetention({ ...retention, [f.key]: Number(e.target.value) })
							}
							disabled={save.pending}
							error={
								!allowBelowFloor && f.floor != null && retention[f.key] < f.floor
							}
							helperText={
								!allowBelowFloor && f.floor != null ? `≥ ${f.floor}` : undefined
							}
							slotProps={{
								htmlInput: { min: allowBelowFloor ? 0 : (f.floor ?? 0), step: 1 },
							}}
							sx={{ width: 100 }}
						/>
					))}
				</Stack>
				<FormControlLabel
					control={
						<Switch
							checked={allowBelowFloor}
							onChange={(e) => setAllowBelowFloor(e.target.checked)}
							disabled={save.pending}
							color="error"
						/>
					}
					label="Allow retention below the org minimum (dangerous)"
				/>
				{allowBelowFloor && (
					<Alert severity="warning">
						Snapshots of this type may be pruned below the org-minimum
						retention. Only use this for data you are not authorised to keep
						longer.
					</Alert>
				)}
				<FormControlLabel
					control={
						<Switch
							checked={autoEnable}
							onChange={(e) => setAutoEnable(e.target.checked)}
							disabled={save.pending}
						/>
					}
					label="Auto-enable this type when a machine advertises it"
				/>
				{floorError.length > 0 && (
					<Alert severity="warning">{floorError.join("; ")}</Alert>
				)}
				{save.error && <Alert severity="error">{save.error.message}</Alert>}
				<Box>
					<GradedAction
						calls="backups/set_type_default"
						action={
							creating
								? `Add default for backup type ${trimmedType}`
								: `Save default for backup type ${value.type}`
						}
					>
						<Button variant="contained" onClick={onSave} disabled={!canSave}>
							{creating
								? save.pending
									? "Adding…"
									: "Add type"
								: save.pending
									? "Saving…"
									: "Save"}
						</Button>
					</GradedAction>
				</Box>
			</Stack>
		</Paper>
	);
}
