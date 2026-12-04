import {
	Alert,
	Button,
	Chip,
	Paper,
	Stack,
	Table,
	TableBody,
	TableCell,
	TableHead,
	TableRow,
	Tooltip,
	Typography,
} from "@mui/material";
import DownloadIcon from "@mui/icons-material/Download";
import HelpIcon from "@mui/icons-material/Help";
import { useApi, useApiAction } from "../api";
import { useCan } from "../hooks/usePermissions";
import { GradedAction } from "./GradedAction";
import ServerRankChip from "./ServerRankChip";
import { versionCompare } from "../lib/valueOrder";
import { serverSortKey } from "../types";

type PairState = "awaiting" | "built" | "failed";

/// Which of the group's environments have a reporting schema for the version
/// they run, which failed, and which are still to be built, so whether an
/// environment's applications can be offered the schema for the version they
/// run or are moving to is answered in one place.
// spec: RPT#alerting
export default function ReportingSchemasSection({
	groupId,
}: {
	groupId: string;
}) {
	const pairs = useApi(
		"reporting_schemas",
		"for_group",
		{ group_id: groupId },
		[groupId],
	);
	const build = useApiAction("reporting_schemas", "build");
	const isAdmin = useCan("reporting_schemas", "write");

	if (pairs.status === "loading" || pairs.status === "idle") return null;
	if (pairs.status === "error") {
		return (
			<Paper variant="outlined" sx={{ p: 2 }}>
				<SectionHeading />
				<Alert severity="error">{pairs.error.message}</Alert>
			</Paper>
		);
	}

	if (pairs.data.length === 0) return null;

	const ask = async (rank: string, versionId: string) => {
		try {
			await build.call({ group_id: groupId, rank, version_id: versionId });
			pairs.reload();
		} catch {
			/* surfaced via build.error */
		}
	};

	return (
		<Paper variant="outlined" sx={{ p: 2 }} data-testid="reporting-schemas">
			<SectionHeading />
			{build.error && (
				<Alert severity="error" sx={{ mb: 1 }}>
					{build.error.message}
				</Alert>
			)}
			<Table size="small">
				<TableHead>
					<TableRow>
						<TableCell>Environment</TableCell>
						<TableCell>Version</TableCell>
						<TableCell>Schema</TableCell>
						<TableCell>On</TableCell>
						<TableCell />
					</TableRow>
				</TableHead>
				<TableBody>
					{[...pairs.data]
						.sort(
							(a, b) =>
								serverSortKey(a) - serverSortKey(b) ||
								versionCompare(a.version, b.version),
						)
						.map((pair) => (
							<TableRow
								key={`${pair.rank}-${pair.version_id}`}
								data-testid="reporting-schema-row"
							>
								<TableCell>
									<ServerRankChip rank={pair.rank} />
								</TableCell>
								<TableCell sx={{ fontFamily: "monospace" }}>
									{pair.version}
								</TableCell>
								<TableCell>
									<StateChip state={pair.state as PairState} error={pair.error} />
								</TableCell>
								<TableCell>
									<Running applications={pair.applications} />
								</TableCell>
								<TableCell align="right">
									<Stack
										direction="row"
										spacing={0.5}
										sx={{ justifyContent: "flex-end", alignItems: "center" }}
									>
										{/* The endpoint is admin-gated, so a reader who
										    cannot call it is not shown a control that
										    answers 403. */}
										{isAdmin && pair.artifact_id && (
											<Tooltip title="Download the SQL this environment is offered">
												<Button
													size="small"
													startIcon={<DownloadIcon />}
													href={`/api/versions/download_artifact?artifact_id=${pair.artifact_id}`}
													download
												>
													SQL
												</Button>
											</Tooltip>
										)}
										{isAdmin && pair.reports_artifact_id && (
											<Tooltip title="Download this environment's reports to import by hand">
												<Button
													size="small"
													startIcon={<DownloadIcon />}
													href={`/api/versions/download_artifact?artifact_id=${pair.reports_artifact_id}`}
													download
												>
													Reports
												</Button>
											</Tooltip>
										)}
										{pair.requested ? (
											<Typography variant="body2" color="text.secondary">
												Build asked for
											</Typography>
										) : (
											// An awaiting pair is already on the worklist, so asking adds nothing.
											isAdmin &&
											pair.state !== "awaiting" && (
												<GradedAction
													calls="reporting_schemas/build"
													action={`Build reporting schema for ${pair.rank} on version ${pair.version}`}
												>
													<Button
														size="small"
														onClick={() => ask(pair.rank, pair.version_id)}
														disabled={build.pending}
													>
														Build again
													</Button>
												</GradedAction>
											)
										)}
									</Stack>
								</TableCell>
							</TableRow>
						))}
				</TableBody>
			</Table>
		</Paper>
	);
}

/// Which of the environment's applications a pair covers.
///
/// A pair is one environment's version, so one row stands for every
/// application on it. The count is what an operator sizes the row by; the names
/// are behind it because a group of any size would otherwise make the table
/// taller than it is wide.
function Running({ applications }: { applications: string[] }) {
	if (applications.length === 0) {
		return (
			<Typography variant="body2" color="text.secondary">
				upgrade plan
			</Typography>
		);
	}

	return (
		<Tooltip title={applications.join(", ")}>
			<Typography variant="body2" sx={{ textDecoration: "underline dotted" }}>
				{applications.length === 1
					? "1 application"
					: `${applications.length} applications`}
			</Typography>
		</Tooltip>
	);
}

function StateChip({
	state,
	error,
}: {
	state: PairState;
	error?: string | null;
}) {
	if (state === "built") {
		return <Chip size="small" color="success" label="Built" />;
	}
	if (state === "awaiting") {
		return <Chip size="small" variant="outlined" label="Awaiting build" />;
	}
	return (
		<Tooltip title={error ?? "the build failed"}>
			<Chip size="small" color="warning" label="Failed" />
		</Tooltip>
	);
}

function SectionHeading() {
	return (
		<Stack direction="row" spacing={1} sx={{ mb: 1, alignItems: "baseline" }}>
			<Typography variant="h6" component="h2">
				Reporting schemas
			</Typography>
			<Tooltip title="One per environment and version this group runs or is moving to, built from a replica of that environment's data." arrow>
				<HelpIcon
					tabIndex={0}
					aria-label="About reporting schemas"
					sx={{ fontSize: 16, color: "text.secondary", alignSelf: "center" }}
				/>
			</Tooltip>
		</Stack>
	);
}
