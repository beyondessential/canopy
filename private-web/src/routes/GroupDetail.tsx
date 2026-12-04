import NotesHistory from "../components/NotesHistory";
import { ProjectPanel } from "../components/ProjectDetails";
import {
	Alert,
	Box,
	Button,
	Chip,
	LinearProgress,
	Paper,
	Stack,
	Typography,
} from "@mui/material";
import AddIcon from "@mui/icons-material/Add";
import ArchiveIcon from "@mui/icons-material/Archive";
import BackupIcon from "@mui/icons-material/Backup";
import EditIcon from "@mui/icons-material/Edit";
import RestoreIcon from "@mui/icons-material/RestoreFromTrash";
import { useState } from "react";
import { Link as RouterLink, useNavigate, useParams } from "react-router-dom";
import GroupDomainsSection from "../components/GroupDomainsSection";
import GroupNamesSection from "../components/GroupNamesSection";
import UndeclaredDnsNamesNotice from "../components/UndeclaredDnsNamesNotice";
import { MaintenanceMarker } from "../components/HealthChip";
import GroupAnsibleSection from "../components/GroupAnsibleSection";
import MigrationTestsSection from "../components/MigrationTestsSection";
import ReportingSchemasSection from "../components/ReportingSchemasSection";
import { OperatorAvatar, connectedFor } from "../components/OperatorAvatars";
import ActiveIncidentCard from "../components/ActiveIncidentCard";
import GroupTree from "../components/GroupTree";
import MaintenanceHeaderButton from "../components/MaintenanceHeaderButton";
import MaintenanceSection from "../components/MaintenanceSection";
import { NoteText } from "../components/Markdown";
import SilencedRefsSection from "../components/SilencedRefsSection";
import { useApi, useApiAction } from "../api";
import { GradedAction } from "../components/GradedAction";
import { useCan } from "../hooks/usePermissions";
import { usePageTitle } from "../hooks/usePageTitle";
import {
	BACKUP_STATUS_INTENT,
	BACKUP_STATUS_LABEL,
	type BackupConfigStatus,
	aggregateOperators,
	type AggregatedOperator,
} from "../types";

export default function GroupDetail() {
	const { id = "" } = useParams<{ id: string }>();
	const navigate = useNavigate();
	// A window declared or lifted below changes what a run on one of this
	// group's environments would be served, and which environments the tree
	// marks, so the page reads one state.
	const [maintenanceTick, setMaintenanceTick] = useState(0);
	const detail = useApi("fleet/groups", "get", { server_group_id: id }, [
		id,
		maintenanceTick,
	]);
	const admin = useCan("groups", "write");
	const archive = useApiAction("fleet/groups", "delete");
	// Only currently-open incidents matter for the active-incident section;
	// closed ones live behind the /incidents filter route. A group holds one
	// per environment plus its own, so there can be several at once.
	const activeIncidents = useApi(
		"incidents",
		"list_for_group",
		{ server_group_id: id, include_closed: false },
		[id],
	);
	// Same payload the status-page card uses, so the operator list here
	// always matches the count shown there.
	const groupStatuses = useApi(
		"statuses",
		"group_details",
		{ server_group_id: id },
		[id],
	);
	usePageTitle(detail.status === "ok" ? detail.data.group.name : "Group");

	if (detail.status === "loading" || detail.status === "idle") {
		return <LinearProgress />;
	}
	if (detail.status === "error") {
		return <Alert severity="error">{detail.error.message}</Alert>;
	}

	const { group, applications, machines, billing_labels } = detail.data;
	const tagEntries = Object.entries(group.tags ?? {});
	const operators =
		groupStatuses.status === "ok"
			? aggregateOperators(groupStatuses.data.members)
			: [];
	const openIncidents =
		activeIncidents.status === "ok" ? activeIncidents.data : [];

	// A group archives when empty, or when every member has gone quiet, in
	// which case archiving cascades to those servers. The card carries that
	// fact: it is the same windowed question the archive itself enforces, and
	// a member unreachable for months is quiet without reading as "gone".
	const allQuiet =
		applications.length === 0 ||
		(groupStatuses.status === "ok" && groupStatuses.data.all_members_quiet);
	const onArchive = async () => {
		const cascade =
			applications.length > 0
				? ` This also archives its ${applications.length} quiet application${applications.length === 1 ? "" : "s"}.`
				: "";
		if (
			!confirm(
				`Archive group "${group.name}"?${cascade} It's hidden from listings but can be restored from the Archived tab.`,
			)
		)
			return;
		try {
			await archive.call({ server_group_id: group.id });
			navigate("/fleet");
		} catch {
			/* surfaced via archive.error */
		}
	};

	return (
		<Stack spacing={3}>
			<Stack
				direction="row"
				spacing={2}
				sx={{ alignItems: "center", justifyContent: "space-between" }}
			>
				<Stack direction="row" spacing={1.5} sx={{ alignItems: "center" }}>
					<Typography variant="h4" component="h1">
						{group.name}
					</Typography>
					{detail.data.maintained && (
						<MaintenanceMarker
							settling={detail.data.maintenance_settling}
							href="#maintenance"
						/>
					)}
				</Stack>
				{admin && (
					<Stack direction="row" spacing={1}>
						<GradedAction
							opens="fleet/machines/create"
							action={`Add machine to group ${group.name}`}
						>
							<Button
								component={RouterLink}
								to={`/fleet/groups/${group.id}/machines/new`}
								variant="contained"
								startIcon={<AddIcon />}
							>
								Add machine
							</Button>
						</GradedAction>
						{!group.deleted_at && (
						<MaintenanceHeaderButton
							scope="group"
							id={group.id}
							targetLabel={group.name}
							onDone={() => setMaintenanceTick((n) => n + 1)}
						/>
						)}
						<GradedAction
							opens="fleet/groups/update"
							action={`Edit group ${group.name}`}
						>
							<Button
								component={RouterLink}
								to={`/fleet/groups/${group.id}/edit`}
								variant="outlined"
								startIcon={<EditIcon />}
							>
								Edit
							</Button>
						</GradedAction>
						{allQuiet && !group.deleted_at && (
							<GradedAction
								calls="fleet/groups/delete"
								action={`Archive group ${group.name}`}
							>
								<Button
									variant="outlined"
									startIcon={<ArchiveIcon />}
									onClick={onArchive}
									disabled={archive.pending}
								>
									Archive
								</Button>
							</GradedAction>
						)}
					</Stack>
				)}
			</Stack>

			{archive.error && (
				<Alert severity="error">{archive.error.message}</Alert>
			)}

			<UndeclaredDnsNamesNotice groupId={group.id} />

			{group.deleted_at && (
				<ArchivedGroupBanner
					groupId={group.id}
					groupName={group.name}
					isAdmin={admin}
					onRestored={detail.reload}
				/>
			)}

			{openIncidents.map((incident) => (
				<ActiveIncidentCard
					key={incident.id}
					incident={incident}
					targetName={incident.rank}
				/>
			))}

			{operators.length > 0 && <OperatorsSection operators={operators} />}

			<ProjectPanel
				groupId={group.id}
				groupName={group.name}
				details={detail.data.project_details}
				onSaved={detail.reload}
			/>

			{group.notes && (
				<Paper variant="outlined" sx={{ p: 2 }}>
					<Typography variant="h6" component="h2" gutterBottom>
						Notes
					</Typography>
					<NoteText>{group.notes}</NoteText>
					<NotesHistory record={{ module: "fleet/groups", id: group.id }} />
				</Paper>
			)}
			{/* Notes that were cleared still have a history. */}
			{!group.notes && (
				<NotesHistory record={{ module: "fleet/groups", id: group.id }} />
			)}

			{tagEntries.length > 0 && (
				<Paper variant="outlined" sx={{ p: 2 }}>
					<Typography variant="h6" component="h2" gutterBottom>
						Tags
					</Typography>
					<Box sx={{ display: "flex", flexWrap: "wrap", gap: 0.5 }}>
						{tagEntries.map(([k, v]) => (
							<Chip
								key={k}
								size="small"
								variant="outlined"
								label={`${k}=${v}`}
							/>
						))}
					</Box>
				</Paper>
			)}

			{billing_labels.length > 0 && (
				<Paper variant="outlined" sx={{ p: 2 }}>
					<Typography variant="h6" component="h2" gutterBottom>
						Billing labels
					</Typography>
					<Typography variant="body2" color="text.secondary" gutterBottom>
						Effective AWS cost-allocation tags for this group's resources.
					</Typography>
					<Box sx={{ display: "flex", flexWrap: "wrap", gap: 0.5 }}>
						{billing_labels.map((t) => (
							<Chip key={t.key} size="small" label={`${t.key}=${t.value}`} />
						))}
					</Box>
				</Paper>
			)}

			<Box>
				<Typography variant="h5" component="h2" gutterBottom>
					Machines ({machines.length})
				</Typography>
				{machines.length === 0 ? (
					<Alert severity="info">
						Nothing in this group yet. Add a machine; the applications on it
						arrive by report.
					</Alert>
				) : (
					<GroupTree
						machines={machines}
						applications={applications}
						environments={detail.data.environments}
						groupName={detail.data.group.name}
					/>
				)}
			</Box>

			<BackupsCard
				groupId={group.id}
				groupName={group.name}
				isAdmin={admin}
			/>

			<MigrationTestsSection groupId={group.id} servers={applications} />
			<ReportingSchemasSection groupId={group.id} />

			<GroupAnsibleSection
				groupId={group.id}
				groupName={group.name}
				machines={machines}
				applications={applications}
				maintenanceTick={maintenanceTick}
				onMaintenanceChange={() => setMaintenanceTick((n) => n + 1)}
			/>

			<GroupDomainsSection groupId={group.id} />
			<GroupNamesSection kind="addresses" groupId={group.id} />
			<GroupNamesSection kind="certificate" groupId={group.id} />

			<MaintenanceSection
				scope="group"
				anchor="maintenance"
				id={group.id}
				targetLabel={group.name}
				reloadKey={maintenanceTick}
				onChanged={() => setMaintenanceTick((n) => n + 1)}
				machineNames={Object.fromEntries(
					machines.map((machine) => [machine.id, machine.name]),
				)}
			/>
			<SilencedRefsSection scope="group" id={group.id} />
		</Stack>
	);
}

/// Compact backups summary on the group detail page: a status chip + link to
/// the full panel, or a "Set up backups" CTA (admin) when no config exists.
function BackupsCard({
	groupId,
	groupName,
	isAdmin,
}: {
	groupId: string;
	groupName: string;
	isAdmin: boolean;
}) {
	const config = useApi(
		"backups",
		"get",
		{ server_group_id: groupId },
		[groupId],
	);
	if (config.status !== "ok") return null;

	return (
		<Paper variant="outlined" sx={{ p: 2 }}>
			<Stack
				direction="row"
				spacing={2}
				sx={{ alignItems: "center", justifyContent: "space-between" }}
			>
				<Stack direction="row" spacing={1.5} sx={{ alignItems: "center" }}>
					<Typography variant="h6" component="h2">
						Backups
					</Typography>
					{config.data && (
						<Chip
							size="small"
							label={
								BACKUP_STATUS_LABEL[
									config.data.status as BackupConfigStatus
								]
							}
							color={
								BACKUP_STATUS_INTENT[
									config.data.status as BackupConfigStatus
								]
							}
						/>
					)}
				</Stack>
				{config.data == null ? (
					isAdmin ? (
						<GradedAction
							opens={["backups/create_shared", "backups/create"]}
							action={`Set up backups for group ${groupName}`}
						>
							<Button
								component={RouterLink}
								to={`/fleet/groups/${groupId}/backups/config`}
								variant="outlined"
								startIcon={<BackupIcon />}
							>
								Set up backups
							</Button>
						</GradedAction>
					) : (
						<Typography variant="body2" color="text.secondary">
							Not set up
						</Typography>
					)
				) : (
					<Button
						component={RouterLink}
						to={`/fleet/groups/${groupId}/backups`}
						variant="outlined"
					>
						View backups
					</Button>
				)}
			</Stack>
		</Paper>
	);
}

/// Distinct people connected across the group's boxes right now (from each
/// member's `external_users` check, deduped by Tailscale login). The same
/// aggregate the status-page card chip counts. Hidden entirely when nobody's
/// connected.
function OperatorsSection({
	operators,
}: {
	operators: AggregatedOperator[];
}) {
	return (
		<Paper variant="outlined" sx={{ p: 2 }}>
			<Typography variant="h6" component="h2" gutterBottom>
				{operators.length} operator{operators.length === 1 ? "" : "s"} in
				the group right now
			</Typography>
			<Stack spacing={1}>
				{operators.map(({ op, machines }) => {
					const dur = connectedFor(op.connected_since);
					return (
						<Stack
							key={op.login}
							direction="row"
							spacing={1.5}
							sx={{ alignItems: "center" }}
						>
							<OperatorAvatar op={op} size={32} />
							<Box>
								<Typography variant="body2">
									{op.name ? `${op.name} (${op.login})` : op.login}
								</Typography>
								<Typography variant="caption" color="text.secondary">
									{[dur && `connected ${dur}`, `on ${machines.join(", ")}`]
										.filter(Boolean)
										.join(" · ")}
								</Typography>
							</Box>
						</Stack>
					);
				})}
			</Stack>
		</Paper>
	);
}


function ArchivedGroupBanner({
	groupId,
	groupName,
	isAdmin,
	onRestored,
}: {
	groupId: string;
	groupName: string;
	isAdmin: boolean;
	onRestored: () => void;
}) {
	const action = useApiAction("fleet/groups", "restore");
	const onRestore = async () => {
		try {
			await action.call({ server_group_id: groupId });
			onRestored();
		} catch {
			/* surfaced via action.error */
		}
	};
	return (
		<Alert
			severity="warning"
			action={
				isAdmin ? (
					<GradedAction
						calls="fleet/groups/restore"
						action={`Restore group ${groupName}`}
					>
						<Button
							size="small"
							startIcon={<RestoreIcon />}
							onClick={onRestore}
							disabled={action.pending}
						>
							{action.pending ? "Restoring…" : "Restore"}
						</Button>
					</GradedAction>
				) : undefined
			}
		>
			This group is archived. Restore it to bring it back to the listings.
			{action.error && <Box sx={{ mt: 1 }}>{action.error.message}</Box>}
		</Alert>
	);
}

