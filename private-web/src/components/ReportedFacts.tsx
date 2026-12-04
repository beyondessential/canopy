import ChevronRightIcon from "@mui/icons-material/ChevronRight";
import {
	Box,
	ButtonBase,
	Collapse,
	Link as MuiLink,
	Table,
	TableBody,
	TableCell,
	TableHead,
	TableRow,
	Typography,
} from "@mui/material";
import { useState } from "react";
import { Link as RouterLink } from "react-router-dom";
import { formatBytes } from "../lib/formatBytes";
import { humanSeconds } from "../lib/humanDuration";
import type { ReportedFact } from "../types";

/// Every field a target's check sources report, beneath its checks and closed
/// until opened. The backend resolves and orders them; each field links to its
/// spread across the fleet.
// spec: FIG#every-reported-field
export default function ReportedFacts({ facts }: { facts: ReportedFact[] }) {
	const [open, setOpen] = useState(false);
	if (facts.length === 0) return null;
	return (
		<Box sx={{ mt: 2 }} data-testid="reported-facts">
			<ButtonBase
				onClick={() => setOpen((o) => !o)}
				aria-expanded={open}
				sx={{
					color: "text.secondary",
					borderRadius: 1,
					"&:hover": { color: "text.primary" },
				}}
			>
				<ChevronRightIcon
					fontSize="small"
					sx={{
						ml: -0.5,
						transition: "transform 150ms",
						transform: open ? "rotate(90deg)" : undefined,
					}}
				/>
				<Typography variant="overline">Facts ({facts.length})</Typography>
			</ButtonBase>
			<Collapse in={open} unmountOnExit>
				<Table size="small">
					<TableHead>
						<TableRow>
							<TableCell sx={{ pl: 0, width: "1%" }}>Source</TableCell>
							<TableCell sx={{ width: "1%" }}>Field</TableCell>
							<TableCell sx={{ pr: 0 }}>Value</TableCell>
						</TableRow>
					</TableHead>
					<TableBody>
						{facts.map((fact) => (
							<TableRow
								key={`${fact.source}:${fact.field}`}
								sx={{ verticalAlign: "top", "&:last-child td": { border: 0 } }}
							>
								<TableCell sx={{ pl: 0, color: "text.secondary", whiteSpace: "nowrap" }}>
									{fact.source}
								</TableCell>
								<TableCell sx={{ whiteSpace: "nowrap" }}>
									<MuiLink
										component={RouterLink}
										to={`/fleet/figures?field=${encodeURIComponent(fact.field)}`}
										title="Spread across the fleet"
										sx={{ fontFamily: "monospace" }}
									>
										{fact.field}
									</MuiLink>
								</TableCell>
								<TableCell sx={{ pr: 0, wordBreak: "break-word" }}>
									<FactValue field={fact.field} value={fact.value} />
								</TableCell>
							</TableRow>
						))}
					</TableBody>
				</Table>
			</Collapse>
		</Box>
	);
}

/// A value as reported: a scalar as it is, a list one item per line, a flat
/// object as `key=value` lines, and anything deeper as compact JSON. A count
/// of bytes or seconds carries its readable form beside it.
function FactValue({ field, value }: { field: string; value: unknown }) {
	const lines = valueLines(value);
	const readable = readableUnit(field, value);
	return (
		<>
			{lines.map((line, index) => (
				<Typography
					// Lines are positional and never reordered.
					key={index}
					variant="body2"
					component="div"
					sx={{ fontFamily: "monospace" }}
				>
					{line}
					{readable && index === 0 && (
						<Box
							component="span"
							sx={{ ml: 1, color: "text.secondary", fontFamily: "inherit" }}
						>
							{readable}
						</Box>
					)}
				</Typography>
			))}
		</>
	);
}

function scalar(value: unknown): string | null {
	if (value === null) return "null";
	if (typeof value === "string") return value;
	if (typeof value === "number" || typeof value === "boolean") {
		return String(value);
	}
	return null;
}

function valueLines(value: unknown): string[] {
	const plain = scalar(value);
	if (plain !== null) return [plain];
	if (Array.isArray(value)) {
		if (value.length === 0) return ["[]"];
		return value.map((item) => scalar(item) ?? JSON.stringify(item));
	}
	if (typeof value === "object" && value !== null) {
		const entries = Object.entries(value);
		if (entries.length === 0) return ["{}"];
		if (entries.every(([, v]) => scalar(v) !== null)) {
			return entries.map(([k, v]) => `${k}=${scalar(v)}`);
		}
		return [JSON.stringify(value)];
	}
	return [JSON.stringify(value)];
}

function readableUnit(field: string, value: unknown): string | null {
	if (typeof value !== "number") return null;
	if (field.endsWith("Bytes")) return formatBytes(value);
	if (field.endsWith("Secs")) return humanSeconds(value);
	return null;
}
