import AddIcon from "@mui/icons-material/Add";
import {
	Alert,
	Box,
	Button,
	Chip,
	Dialog,
	DialogActions,
	DialogContent,
	DialogTitle,
	LinearProgress,
	MenuItem,
	Paper,
	Stack,
	Table,
	TableBody,
	TableCell,
	TableHead,
	TableRow,
	TextField,
	Typography,
} from "@mui/material";
import { useMemo, useState } from "react";
import { Link as RouterLink } from "react-router-dom";
import { useApi, useApiAction } from "../../api";
import { GradedAction } from "../../components/GradedAction";
import TimeAgo from "../../components/TimeAgo";
import { useCan } from "../../hooks/usePermissions";
import { usePageTitle } from "../../hooks/usePageTitle";
import type { ApiResponse } from "../../types";
import NotFound from "../NotFound";
import { HowChip, mono } from "./shared";

type Row = ApiResponse<"principals", "list">[number];

export const KIND_LABEL: Record<string, string> = {
	person: "Person",
	machine: "Machine",
	service: "Service",
	ci_workflow: "CI workflow",
	fleet_query_agent: "Fleet query agent",
};

const WEEK_MS = 7 * 24 * 60 * 60 * 1000;

function needsAttention(row: Row): boolean {
	return (
		row.principal.suspended_at != null ||
		row.has_revoked_credential ||
		(row.holding_ends_at != null &&
			Date.parse(row.holding_ends_at) - Date.now() < WEEK_MS)
	);
}

/** Whether the row is one the list holds back: a machine, or a person whose
 * only role comes from the default tailnet grant. */
function routine(row: Row): boolean {
	if (row.principal.kind === "machine") return true;
	return (
		row.principal.kind === "person" &&
		row.roles.length > 0 &&
		row.roles.every(
			(role) =>
				role.how === "grant" && role.name == null && role.origin === "tailnet",
		)
	);
}

/** The principals Canopy knows, those needing attention first.
 * spec: ACC#principals-list */
export default function Principals() {
	usePageTitle("Principals");
	const canRead = useCan("principals", "read");
	if (!canRead) return <NotFound />;
	return <PrincipalsPage />;
}

function PrincipalsPage() {
	const read = useApi("principals", "list");
	const canWrite = useCan("principals", "write");
	const [showRoutine, setShowRoutine] = useState(false);
	const [creating, setCreating] = useState(false);

	const [attention, routineRows, rest] = useMemo(() => {
		if (read.status !== "ok") return [[], [], []] as Row[][];
		const attention = read.data.filter(needsAttention);
		const others = read.data.filter((row) => !needsAttention(row));
		return [
			attention,
			others.filter(routine),
			others.filter((row) => !routine(row)),
		];
	}, [read]);

	if (read.status === "loading" || read.status === "idle") {
		return <LinearProgress />;
	}
	if (read.status === "error") {
		return <Alert severity="error">{read.error.message}</Alert>;
	}

	const shown = [...attention, ...rest, ...(showRoutine ? routineRows : [])];
	const machines = routineRows.filter(
		(row) => row.principal.kind === "machine",
	).length;
	const people = routineRows.length - machines;

	return (
		<Stack spacing={2}>
			{canWrite && (
				<Box>
					<GradedAction opens="principals/create" action="Create a principal">
						<Button
							startIcon={<AddIcon />}
							variant="contained"
							onClick={() => setCreating(true)}
						>
							Create principal
						</Button>
					</GradedAction>
				</Box>
			)}
			<Paper variant="outlined">
				<Table aria-label="Principals">
					<TableHead>
						<TableRow>
							<TableCell>Name</TableCell>
							<TableCell>Credentials</TableCell>
							<TableCell>Roles</TableCell>
							<TableCell>Last matched</TableCell>
							<TableCell>Status</TableCell>
						</TableRow>
					</TableHead>
					<TableBody>
						{shown.map((row) => (
							<PrincipalRow key={row.principal.id} row={row} />
						))}
						{routineRows.length > 0 && (
							<TableRow>
								<TableCell colSpan={5}>
									<Button size="small" onClick={() => setShowRoutine(!showRoutine)}>
										{showRoutine ? "Hide" : "Show"}{" "}
										{[
											machines > 0 && `${machines} machine${machines === 1 ? "" : "s"}`,
											people > 0 &&
												`${people} ${people === 1 ? "person" : "people"} holding only the default role`,
										]
											.filter(Boolean)
											.join(" and ")}
									</Button>
								</TableCell>
							</TableRow>
						)}
					</TableBody>
				</Table>
			</Paper>
			<CreateDialog
				open={creating}
				onClose={() => setCreating(false)}
				onCreated={() => {
					setCreating(false);
					read.reload();
				}}
			/>
		</Stack>
	);
}

function PrincipalRow({ row }: { row: Row }) {
	const { principal } = row;
	return (
		<TableRow aria-label={principal.name}>
			<TableCell>
				<Typography
					component={RouterLink}
					to={`/settings/access/principals/${principal.id}`}
					variant="body2"
					sx={{ ...mono, textDecoration: "none" }}
				>
					{principal.name}
				</Typography>
				<Typography variant="caption" color="text.secondary" component="div">
					{KIND_LABEL[principal.kind]}
				</Typography>
			</TableCell>
			<TableCell>
				{row.credential_kinds.map((kind) => (
					<Chip
						key={kind}
						size="small"
						label={kind.replace(/_/g, " ")}
						sx={{ mr: 0.5 }}
					/>
				))}
				{row.has_revoked_credential && (
					<Chip size="small" color="warning" label="revoked credential" />
				)}
			</TableCell>
			<TableCell>
				{row.roles.map((role) => (
					<Box
						key={`${role.role_id}-${role.how}-${"grant_id" in role ? role.grant_id : ""}`}
						sx={{ display: "flex", gap: 0.5, alignItems: "center" }}
					>
						<Typography variant="body2">{role.role_name}</Typography>
						<HowChip how={role} />
					</Box>
				))}
				{row.holding_ends_at && (
					<Typography variant="caption" color="warning.main" component="div">
						a holding ends <TimeAgo timestamp={row.holding_ends_at} />
					</Typography>
				)}
			</TableCell>
			<TableCell>
				{principal.last_matched_at ? (
					<TimeAgo timestamp={principal.last_matched_at} />
				) : (
					"never"
				)}
			</TableCell>
			<TableCell>
				{principal.suspended_at ? (
					<Chip size="small" color="error" label="Suspended" />
				) : (
					"Live"
				)}
			</TableCell>
		</TableRow>
	);
}

function CreateDialog({
	open,
	onClose,
	onCreated,
}: {
	open: boolean;
	onClose: () => void;
	onCreated: () => void;
}) {
	const [kind, setKind] = useState("service");
	const [name, setName] = useState("");
	const create = useApiAction("principals", "create");
	const submit = async () => {
		await create.call({ kind, name });
		setName("");
		onCreated();
	};
	return (
		<Dialog open={open} onClose={onClose} fullWidth maxWidth="xs">
			<DialogTitle>Create principal</DialogTitle>
			<DialogContent>
				<Stack spacing={2} sx={{ pt: 1 }}>
					<TextField
						select
						label="Kind"
						value={kind}
						onChange={(e) => setKind(e.target.value)}
					>
						<MenuItem value="service">Service</MenuItem>
						<MenuItem value="ci_workflow">CI workflow</MenuItem>
						<MenuItem value="fleet_query_agent">Fleet query agent</MenuItem>
					</TextField>
					<TextField
						label="Name"
						value={name}
						onChange={(e) => setName(e.target.value)}
						autoFocus
					/>
					{create.error && <Alert severity="error">{create.error.message}</Alert>}
				</Stack>
			</DialogContent>
			<DialogActions>
				<Button onClick={onClose}>Cancel</Button>
				<GradedAction calls="principals/create" action="Create a principal">
					<Button
						variant="contained"
						disabled={create.pending || name.trim() === ""}
						onClick={submit}
					>
						Create
					</Button>
				</GradedAction>
			</DialogActions>
		</Dialog>
	);
}
