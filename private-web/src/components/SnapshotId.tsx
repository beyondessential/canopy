import { Stack, Typography } from "@mui/material";

import { formatBytes } from "../lib/formatBytes";
import { CopyButton } from "./CopyButton";
import TimeAgo from "./TimeAgo";

/// A kopia snapshot id shown truncated (they're long and opaque), with a button
/// to copy the full value. Renders "—" when there's no snapshot.
export function SnapshotId({ id }: { id: string | null | undefined }) {
	if (!id) return <>—</>;
	const short = id.length > 12 ? `${id.slice(0, 12)}…` : id;
	return (
		<Stack
			direction="row"
			spacing={0.5}
			component="span"
			sx={{ alignItems: "center" }}
		>
			<Typography
				component="code"
				variant="body2"
				sx={{ fontFamily: "monospace" }}
				title={id}
			>
				{short}
			</Typography>
			<CopyButton value={id} label="Copy snapshot ID" />
		</Stack>
	);
}

/// The latest snapshot for a backup type: its id (copyable), when it was taken,
/// and how much it uploaded. Renders an explicit "no snapshot yet" when the
/// type has never produced a successful backup.
export function LatestSnapshot({
	id,
	at,
	bytes,
}: {
	id: string | null | undefined;
	at: string | null | undefined;
	bytes: number | null | undefined;
}) {
	if (!id && !at) {
		return (
			<Typography variant="caption" color="text.secondary">
				no snapshot yet
			</Typography>
		);
	}
	return (
		<Stack
			direction="row"
			spacing={1}
			useFlexGap
			sx={{ alignItems: "center", flexWrap: "wrap" }}
		>
			<SnapshotId id={id} />
			{at && (
				<Typography variant="caption" color="text.secondary">
					<TimeAgo timestamp={at} />
				</Typography>
			)}
			{bytes != null && (
				<Typography variant="caption" color="text.secondary">
					{formatBytes(bytes)}
				</Typography>
			)}
		</Stack>
	);
}
