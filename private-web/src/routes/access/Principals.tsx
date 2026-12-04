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
	Pagination,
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
import { useState } from "react";
import { Link as RouterLink } from "react-router-dom";
import { useApi, useApiAction } from "../../api";
import { GradedAction } from "../../components/GradedAction";
import TimeAgo from "../../components/TimeAgo";
import { useCan } from "../../hooks/usePermissions";
import { usePageTitle } from "../../hooks/usePageTitle";
import type { ApiResponse } from "../../types";
import NotFound from "../NotFound";
import { HowChip, mono } from "./shared";

type Row = ApiResponse<"principals", "list">["shown"][number];

/// The fleet comes a page at a time, as the devices list it replaces did.
const HELD_BACK_PAGE = 25;

export const KIND_LABEL: Record<string, string> = {
	person: "Person",
	machine: "Machine",
	service: "Service",
	ci_workflow: "CI workflow",
	fleet_query_agent: "Fleet query agent",
};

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
	// The fleet's machines are most of the principals, so they are read only
	// once the operator asks for them.
	const [heldPage, setHeldPage] = useState(0);
	const heldBack = useApi(
		"principals",
		"list",
		{ held_back: true, limit: HELD_BACK_PAGE, offset: heldPage * HELD_BACK_PAGE },
		[showRoutine, heldPage],
		{ skip: !showRoutine },
	);

	if (read.status === "loading" || read.status === "idle") {
		return <LinearProgress />;
	}
	if (read.status === "error") {
		return <Alert severity="error">{read.error.message}</Alert>;
	}

	const machines = read.data.held_back_machines;
	const people = read.data.held_back_people;
	const shown = [
		...read.data.shown,
		...(showRoutine && heldBack.status === "ok" ? heldBack.data.shown : []),
	];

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
						{showRoutine &&
							(heldBack.status === "loading" || heldBack.status === "idle") && (
								<TableRow>
									<TableCell colSpan={5}>
										<LinearProgress />
									</TableCell>
								</TableRow>
							)}
						{showRoutine && heldBack.status === "error" && (
							<TableRow>
								<TableCell colSpan={5}>
									<Alert severity="error">{heldBack.error.message}</Alert>
								</TableCell>
							</TableRow>
						)}
						{machines + people > 0 && (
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
						{showRoutine && machines + people > HELD_BACK_PAGE && (
							<TableRow>
								<TableCell colSpan={5}>
									<Pagination
										size="small"
										count={Math.ceil((machines + people) / HELD_BACK_PAGE)}
										page={heldPage + 1}
										onChange={(_, next) => setHeldPage(next - 1)}
									/>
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
