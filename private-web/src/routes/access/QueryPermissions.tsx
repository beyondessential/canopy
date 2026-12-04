import {
	Alert,
	Box,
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
import { useState } from "react";
import { Link as RouterLink } from "react-router-dom";
import { useApi } from "../../api";
import { HowChip, mono, useCatalogue } from "./shared";
import TimeAgo from "../../components/TimeAgo";
import { useCan } from "../../hooks/usePermissions";
import { usePageTitle } from "../../hooks/usePageTitle";
import NotFound from "../NotFound";

/** "Who can [verb] [noun]?" spec: ACC#query-permissions */
export default function QueryPermissions() {
	usePageTitle("Query permissions");
	const canRead = useCan("principals", "read");
	if (!canRead) return <NotFound />;
	return <Page />;
}

function Page() {
	const catalogue = useCatalogue();
	const [noun, setNoun] = useState("machines");
	const [verb, setVerb] = useState("write");
	const info = catalogue?.find((n) => n.noun === noun);
	const verbs = info?.verbs ?? ["read", "write"];
	const effectiveVerb = verbs.includes(verb as never) ? verb : verbs[0];
	const answer = useApi("query_permissions", "ask", { noun, verb: effectiveVerb }, [noun, effectiveVerb], {
		skip: !catalogue,
	});

	return (
		<Stack spacing={2}>
			<Stack direction="row" spacing={1} sx={{ alignItems: "center" }}>
				<Typography>Who can</Typography>
				<TextField select size="small" value={effectiveVerb} onChange={(e) => setVerb(e.target.value)} slotProps={{ htmlInput: { "aria-label": "Verb" } }}>
					{verbs.map((v) => (
						<MenuItem key={v} value={v}>
							{v}
						</MenuItem>
					))}
				</TextField>
				<TextField select size="small" value={noun} onChange={(e) => setNoun(e.target.value)} slotProps={{ htmlInput: { "aria-label": "Noun" } }} sx={{ minWidth: 260 }}>
					{(catalogue ?? []).map((n) => (
						<MenuItem key={n.noun} value={n.noun}>
							{n.label}
						</MenuItem>
					))}
				</TextField>
				<Typography>?</Typography>
			</Stack>
			{answer.status === "error" && <Alert severity="error">{answer.error.message}</Alert>}
			{(answer.status === "loading" || answer.status === "idle") && <LinearProgress />}
			{answer.status === "ok" && (
				<>
					<Paper variant="outlined">
						<Table aria-label="Who can">
							<TableHead>
								<TableRow>
									<TableCell>Principal</TableCell>
									<TableCell>Through</TableCell>
									<TableCell>Last matched</TableCell>
								</TableRow>
							</TableHead>
							<TableBody>
								{[...answer.data.holders, ...answer.data.suspended].map((holder) => (
									<TableRow key={holder.principal_id} aria-label={holder.name}>
										<TableCell>
											<Typography
												component={RouterLink}
												to={`/settings/access/principals/${holder.principal_id}`}
												variant="body2"
												sx={{ ...mono, textDecoration: "none" }}
											>
												{holder.name}
											</Typography>
											{holder.suspended_reason && (
												<Typography variant="caption" color="error" component="div">
													Suspended: {holder.suspended_reason}
												</Typography>
											)}
										</TableCell>
										<TableCell>
											{holder.ways.map((way) => (
												<Box key={`${way.role_id}-${way.how}-${"grant_id" in way ? way.grant_id : ""}`} sx={{ display: "flex", gap: 0.5, alignItems: "center" }}>
													<Typography variant="body2">{way.role_name}</Typography>
													<HowChip how={way} />
												</Box>
											))}
										</TableCell>
										<TableCell>
											{holder.last_matched_at ? <TimeAgo timestamp={holder.last_matched_at} /> : "never"}
										</TableCell>
									</TableRow>
								))}
							</TableBody>
						</Table>
					</Paper>
					{answer.data.machines > 0 && (
						<Typography variant="body2" color="text.secondary">
							{answer.data.machines} machine{answer.data.machines === 1 ? "" : "s"} hold it too.
						</Typography>
					)}
				</>
			)}
		</Stack>
	);
}
