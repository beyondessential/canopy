//! WAL archiving: the switch at each layer, a machine's archives with what
//! inspection found in them, and the archiving schedule's layers.
// spec: BKO#wal-archiving
// spec: BKO#while-wal-is-archived

import {
	Alert,
	Box,
	Button,
	Chip,
	Dialog,
	DialogActions,
	DialogContent,
	DialogTitle,
	MenuItem,
	Paper,
	Stack,
	Table,
	TableBody,
	TableCell,
	TableHead,
	TableRow,
	TextField,
	Tooltip,
	Typography,
} from "@mui/material";
import { useState } from "react";
import { useApi, useApiAction } from "../api";
import { formatBytes } from "../lib/formatBytes";
import type {
	ArchiveRow,
	ArchivingScheduleView,
	MachineArchiving,
	ScheduleLayer,
	SwitchSetting,
} from "../types";
import {
	ScheduleEditor,
	ScheduleHistory,
	ScheduleLayerChip,
	ScheduleSummary,
	useScheduleState,
} from "./BackupSchedule";
import { GradedAction } from "./GradedAction";
import TimeAgo from "./TimeAgo";

/** Which layer is addressed, and the id it needs. */
interface Layer {
	layer: ScheduleLayer;
	groupId?: string;
	machineId?: string;
}

function layerArgs({ layer, groupId, machineId }: Layer) {
	return {
		layer,
		server_group_id: groupId ?? null,
		machine_id: machineId ?? null,
	};
}

const LAYER_NAME: Record<ScheduleLayer, string> = {
	fleet: "fleet default",
	group: "group setting",
	machine: "machine setting",
};

const STATE_LABEL: Record<string, string> = {
	"not-ready": "Not ready",
	ready: "Ready",
	"waiting-restart": "Waiting on restart",
	archiving: "Archiving",
};

const STATE_COLOUR: Record<string, "default" | "success" | "warning" | "info"> =
	{
		"not-ready": "warning",
		ready: "default",
		"waiting-restart": "info",
		archiving: "success",
	};

// ── The switch ─────────────────────────────────────────────────────────────

type SwitchChoice = "on" | "off" | "inherit";

/** One layer's setting, with who set it, and its editor. */
export function SwitchControl({
	at,
	setting,
	inherited,
	refusedOn,
	onChanged,
	label,
}: {
	at: Layer;
	setting: SwitchSetting | null | undefined;
	/** What clearing this layer falls back to, and from where; none at the
	 * fleet layer, where clearing means off. */
	inherited?: { enabled: boolean; layer: string | null } | null;
	/** Why "on" is refused at this layer, when it is. */
	refusedOn?: string | null;
	onChanged: () => void;
	label: string;
}) {
	const set = useApiAction("wal_archiving", "set_switch");
	const value: SwitchChoice = setting
		? setting.enabled
			? "on"
			: "off"
		: "inherit";
	const inheritLabel =
		at.layer === "fleet"
			? "Not set (off)"
			: `Inherit (${inherited?.enabled ? "on" : "off"}${inherited?.layer ? `, ${LAYER_NAME[inherited.layer as ScheduleLayer]}` : ""})`;

	const choose = async (choice: SwitchChoice) => {
		if (choice === value) return;
		try {
			await set.call({
				...layerArgs(at),
				enabled: choice === "inherit" ? null : choice === "on",
			});
			onChanged();
		} catch {
			/* surfaced via set.error */
		}
	};

	return (
		<Stack spacing={0.5}>
			<Stack
				direction="row"
				spacing={1.5}
				sx={{ alignItems: "center", flexWrap: "wrap", rowGap: 1 }}
			>
				<GradedAction calls="wal_archiving/set_switch" action={`Set ${label}`}>
					<TextField
						select
						size="small"
						label={label}
						value={value}
						disabled={set.pending}
						onChange={(e) => choose(e.target.value as SwitchChoice)}
						sx={{ minWidth: 220 }}
						slotProps={{ htmlInput: { "aria-label": label } }}
					>
						<MenuItem value="on" disabled={!!refusedOn && value !== "on"}>
							On
						</MenuItem>
						<MenuItem value="off">Off</MenuItem>
						<MenuItem value="inherit">{inheritLabel}</MenuItem>
					</TextField>
				</GradedAction>
				{setting && (
					<Typography variant="caption" color="text.secondary">
						{setting.set_by ? `${setting.set_by}, ` : ""}
						<TimeAgo timestamp={setting.set_at} />
					</Typography>
				)}
			</Stack>
			{refusedOn && value !== "on" && (
				<Typography variant="caption" color="text.secondary">
					{refusedOn}
				</Typography>
			)}
			{set.error && <Alert severity="error">{set.error.message}</Alert>}
		</Stack>
	);
}

// ── Archives ───────────────────────────────────────────────────────────────

function day(iso: string) {
	return new Date(iso).toLocaleString(undefined, {
		dateStyle: "medium",
		timeStyle: "short",
	});
}

function Span({ from, to }: { from: string; to: string }) {
	return (
		<>
			{day(from)} to {day(to)}
		</>
	);
}

/** A machine's archives: state, what it can recover to, gaps, the newest
 * segment's age, size, and the current timeline and positions. */
export function ArchivesTable({ archives }: { archives: ArchiveRow[] }) {
	if (archives.length === 0) {
		return (
			<Typography variant="body2" color="text.secondary">
				No archivable postgres clusters reported.
			</Typography>
		);
	}
	return (
		<Table size="small" data-testid="wal-archives">
			<TableHead>
				<TableRow>
					<TableCell>Cluster</TableCell>
					<TableCell>State</TableCell>
					<TableCell>Recoverable</TableCell>
					<TableCell>Gaps</TableCell>
					<TableCell>Newest segment</TableCell>
					<TableCell align="right">Size</TableCell>
				</TableRow>
			</TableHead>
			<TableBody>
				{archives.map((row) => (
					<ArchiveTableRow key={row.archive.id} row={row} />
				))}
			</TableBody>
		</Table>
	);
}

function ArchiveTableRow({ row }: { row: ArchiveRow }) {
	const a = row.archive;
	const { ranges, gaps, uncovered_gap } = row.analysis;
	const window =
		ranges.length > 0
			? { from: ranges[0].from, to: ranges[ranges.length - 1].to }
			: null;
	return (
		<TableRow
			data-testid={`wal-archive-${a.system_identifier}`}
			sx={{ opacity: a.current ? 1 : 0.6, verticalAlign: "top" }}
		>
			<TableCell>
				<Typography variant="body2" sx={{ fontFamily: "monospace" }}>
					{a.system_identifier}
				</Typography>
				<Typography variant="caption" color="text.secondary">
					{a.base_type} · postgres {a.major_version}
					{!a.current && " · no longer reported"}
				</Typography>
			</TableCell>
			<TableCell>
				<Stack spacing={0.5} sx={{ alignItems: "flex-start" }}>
					<Tooltip title={a.not_ready_reason ?? ""}>
						<Chip
							size="small"
							label={STATE_LABEL[a.state] ?? a.state}
							color={STATE_COLOUR[a.state] ?? "default"}
							variant="outlined"
						/>
					</Tooltip>
					{a.stalled_since && (
						<Chip
							size="small"
							color="warning"
							label={
								<>
									Stalled <TimeAgo timestamp={a.stalled_since} />
								</>
							}
						/>
					)}
					{a.state === "not-ready" && a.not_ready_reason && (
						<Typography variant="caption" color="text.secondary">
							{a.not_ready_reason}
						</Typography>
					)}
					{row.not_named_because && (
						<Typography variant="caption" color="text.secondary">
							Not asked to archive: {row.not_named_because}
						</Typography>
					)}
					{a.current && a.timeline != null && (
						<Typography variant="caption" color="text.secondary">
							Timeline {a.timeline} · written {a.written_lsn ?? "?"} ·
							archived {a.last_archived_segment ?? "none"}
						</Typography>
					)}
				</Stack>
			</TableCell>
			<TableCell>
				{window ? (
					<Stack spacing={0.25}>
						<Typography variant="body2">
							<Span from={window.from} to={window.to} />
						</Typography>
						{ranges.length > 1 &&
							ranges.map((r) => (
								<Typography
									key={r.from}
									variant="caption"
									color="text.secondary"
								>
									<Span from={r.from} to={r.to} />
								</Typography>
							))}
					</Stack>
				) : (
					<Typography variant="body2" color="text.secondary">
						{a.inspected_at ? "No point yet" : "Not inspected yet"}
					</Typography>
				)}
			</TableCell>
			<TableCell>
				{gaps.length === 0 ? (
					<Typography variant="body2" color="text.secondary">
						None
					</Typography>
				) : (
					<Stack spacing={0.25}>
						{gaps.map((g) => (
							<Typography
								key={`${g.timeline}:${g.after_segment}`}
								variant="caption"
								color={
									uncovered_gap?.after_segment === g.after_segment
										? "warning.main"
										: "text.secondary"
								}
							>
								<Span from={g.from} to={g.to} />
							</Typography>
						))}
					</Stack>
				)}
			</TableCell>
			<TableCell>
				{a.newest_landed_at ? (
					<TimeAgo timestamp={a.newest_landed_at} />
				) : (
					<Typography variant="body2" color="text.secondary">
						None
					</Typography>
				)}
			</TableCell>
			<TableCell align="right">
				{a.size_bytes != null ? formatBytes(a.size_bytes) : "—"}
			</TableCell>
		</TableRow>
	);
}

// ── Archiving schedules ────────────────────────────────────────────────────

/** Each type's archiving schedule at one layer, with its editor. */
export function ArchivingSchedules({
	at,
	reloadKey = 0,
}: {
	at: Layer;
	reloadKey?: number;
}) {
	const [tick, setTick] = useState(0);
	const schedules = useApi(
		"wal_archiving",
		"schedules",
		{
			server_group_id: at.groupId ?? null,
			machine_id: at.machineId ?? null,
		},
		[at.groupId, at.machineId, tick, reloadKey],
	);
	if (schedules.status !== "ok" || schedules.data.length === 0) return null;
	return (
		<Stack spacing={1} data-testid="archiving-schedules">
			<Typography variant="subtitle2">While WAL is archived</Typography>
			{schedules.data.map((s) => (
				<ArchivingScheduleRow
					key={s.type}
					at={at}
					view={s}
					onChanged={() => setTick((t) => t + 1)}
				/>
			))}
		</Stack>
	);
}

function ownOverride(at: Layer, view: ArchivingScheduleView) {
	switch (at.layer) {
		case "fleet":
			return view.fleet_set ? view.fleet : null;
		case "group":
			return view.group ?? null;
		case "machine":
			return view.machine ?? null;
	}
}

function ArchivingScheduleRow({
	at,
	view,
	onChanged,
}: {
	at: Layer;
	view: ArchivingScheduleView;
	onChanged: () => void;
}) {
	const [open, setOpen] = useState(false);
	const own = ownOverride(at, view);
	const label = `${view.type} archiving schedule`;
	return (
		<Stack
			direction="row"
			spacing={1}
			sx={{ alignItems: "center", flexWrap: "wrap", rowGap: 0.5 }}
			data-testid={`archiving-schedule-${view.type}`}
		>
			<Typography variant="body2" sx={{ minWidth: 160 }}>
				{view.type}
			</Typography>
			<Typography variant="body2">
				<ScheduleSummary schedule={view.effective} />
			</Typography>
			<ScheduleLayerChip layer={view.effective_layer} />
			{view.follows && (
				<Chip
					size="small"
					variant="outlined"
					label={
						view.follows.chain === "archiving"
							? "In use"
							: "Ordinary schedule in use"
					}
				/>
			)}
			<GradedAction
				opens={["wal_archiving/set_schedule", "wal_archiving/clear_schedule"]}
				action={`Edit ${label}`}
			>
				<Button
					size="small"
					aria-label={`Edit ${label}`}
					onClick={() => setOpen(true)}
				>
					{own ? "Edit" : at.layer === "fleet" ? "Set" : "Override"}
				</Button>
			</GradedAction>
			{open && (
				<ArchivingScheduleDialog
					at={at}
					view={view}
					own={own}
					onClose={() => setOpen(false)}
					onChanged={() => {
						setOpen(false);
						onChanged();
					}}
				/>
			)}
		</Stack>
	);
}

function ArchivingScheduleDialog({
	at,
	view,
	own,
	onClose,
	onChanged,
}: {
	at: Layer;
	view: ArchivingScheduleView;
	own: ArchivingScheduleView["fleet"] | null;
	onClose: () => void;
	onChanged: () => void;
}) {
	const set = useApiAction("wal_archiving", "set_schedule");
	const clear = useApiAction("wal_archiving", "clear_schedule");
	const state = useScheduleState(own ?? view.effective, {
		type: view.type,
		groupId: at.groupId,
		machineId: at.machineId,
	});
	const pending = set.pending || clear.pending;
	const error = set.error || clear.error;

	const save = async () => {
		if (!state.schedule) return;
		try {
			await set.call({
				...layerArgs(at),
				type: view.type,
				schedule: state.schedule,
			});
			onChanged();
		} catch {
			/* surfaced via set.error */
		}
	};
	const reset = async () => {
		try {
			await clear.call({ ...layerArgs(at), type: view.type });
			onChanged();
		} catch {
			/* surfaced via clear.error */
		}
	};

	return (
		<Dialog open onClose={onClose} maxWidth="sm" fullWidth>
			<DialogTitle>{view.type} schedule while WAL is archived</DialogTitle>
			<DialogContent>
				<Stack spacing={1.5} sx={{ mt: 1 }}>
					{!own && (
						<Alert severity="info" icon={false}>
							Following <ScheduleSummary schedule={view.effective} />.
						</Alert>
					)}
					<ScheduleEditor state={state} disabled={pending} />
					<ScheduleHistory
						layer={at.layer}
						type={view.type}
						groupId={at.groupId}
						machineId={at.machineId}
						chain="archiving"
					/>
					{error && <Alert severity="error">{error.message}</Alert>}
				</Stack>
			</DialogContent>
			<DialogActions>
				{own && (
					<GradedAction
						calls="wal_archiving/clear_schedule"
						action={`Reset ${view.type} archiving schedule`}
					>
						<Button onClick={reset} disabled={pending}>
							{at.layer === "fleet" ? "Reset to weekly" : "Reset"}
						</Button>
					</GradedAction>
				)}
				<Button onClick={onClose} disabled={pending}>
					Cancel
				</Button>
				<GradedAction
					calls="wal_archiving/set_schedule"
					action={`Save ${view.type} archiving schedule`}
				>
					<Button
						variant="contained"
						onClick={save}
						disabled={pending || !state.schedule}
					>
						Save
					</Button>
				</GradedAction>
			</DialogActions>
		</Dialog>
	);
}

// ── Sections ───────────────────────────────────────────────────────────────

/** What a machine's switch falls back to without its own setting. */
function fallbackOf(
	group: SwitchSetting | null | undefined,
	fleet: SwitchSetting | null | undefined,
) {
	if (group) return { enabled: group.enabled, layer: "group" };
	if (fleet) return { enabled: fleet.enabled, layer: "fleet" };
	return { enabled: false, layer: null };
}

/** The fleet default, for the backup defaults page. */
export function FleetWalArchiving() {
	const [tick, setTick] = useState(0);
	const view = useApi("wal_archiving", "view", {}, [tick]);
	return (
		<Paper variant="outlined" sx={{ p: 2 }} data-testid="wal-archiving">
			<Stack spacing={2}>
				<Typography variant="h6">WAL archiving</Typography>
				{view.status === "ok" && (
					<SwitchControl
						at={{ layer: "fleet" }}
						setting={view.data.fleet}
						label="WAL archiving fleet default"
						onChanged={() => setTick((t) => t + 1)}
					/>
				)}
				<ArchivingSchedules at={{ layer: "fleet" }} />
			</Stack>
		</Paper>
	);
}

/** A group's setting, each of its machines' settings and archives, and the
 * group's archiving schedules, for the group's backup view. */
export function GroupWalArchiving({ groupId }: { groupId: string }) {
	const [tick, setTick] = useState(0);
	const reload = () => setTick((t) => t + 1);
	const view = useApi(
		"wal_archiving",
		"view",
		{ server_group_id: groupId },
		[groupId, tick],
	);
	if (view.status !== "ok") return null;
	const { fleet, group, machines } = view.data;
	return (
		<Paper variant="outlined" sx={{ p: 2 }} data-testid="wal-archiving">
			<Stack spacing={2}>
				<Typography variant="h6">WAL archiving</Typography>
				<SwitchControl
					at={{ layer: "group", groupId }}
					setting={group}
					inherited={{ enabled: fleet?.enabled ?? false, layer: "fleet" }}
					label="WAL archiving for this group"
					onChanged={reload}
				/>
				{machines.map((m) => (
					<MachineArchivingBlock
						key={m.machine_id}
						machine={m}
						fallback={fallbackOf(group, fleet)}
						onChanged={reload}
						showName
					/>
				))}
				<ArchivingSchedules at={{ layer: "group", groupId }} />
			</Stack>
		</Paper>
	);
}

/** A machine's setting and archives, and its archiving schedule overrides,
 * for the machine's page. */
export function MachineWalArchiving({ machineId }: { machineId: string }) {
	const [tick, setTick] = useState(0);
	const reload = () => setTick((t) => t + 1);
	const view = useApi(
		"wal_archiving",
		"view",
		{ machine_id: machineId },
		[machineId, tick],
	);
	if (view.status !== "ok") return null;
	const machine = view.data.machines[0];
	if (!machine) return null;
	if (machine.archives.length === 0 && !machine.setting) return null;
	return (
		<Box data-testid="wal-archiving">
			<Stack spacing={2}>
				<Typography variant="subtitle1">WAL archiving</Typography>
				<MachineArchivingBlock
					machine={machine}
					fallback={fallbackOf(view.data.group, view.data.fleet)}
					onChanged={reload}
				/>
				<ArchivingSchedules
					at={{ layer: "machine", machineId }}
					reloadKey={tick}
				/>
			</Stack>
		</Box>
	);
}

function MachineArchivingBlock({
	machine,
	fallback,
	onChanged,
	showName = false,
}: {
	machine: MachineArchiving;
	/** What clearing the machine's setting falls back to. */
	fallback: { enabled: boolean; layer: string | null };
	onChanged: () => void;
	showName?: boolean;
}) {
	return (
		<Stack spacing={1} data-testid={`wal-machine-${machine.machine_id}`}>
			{showName && (
				<Typography variant="subtitle2">{machine.machine_name}</Typography>
			)}
			<SwitchControl
				at={{ layer: "machine", machineId: machine.machine_id }}
				setting={machine.setting}
				inherited={fallback}
				refusedOn={
					machine.can_archive
						? null
						: "No postgres cluster on this machine can archive."
				}
				label={`WAL archiving for ${machine.machine_name}`}
				onChanged={onChanged}
			/>
			<ArchivesTable archives={machine.archives} />
		</Stack>
	);
}

