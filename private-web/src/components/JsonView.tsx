import { Box, Link } from "@mui/material";
import { useState } from "react";
import { Link as RouterLink } from "react-router-dom";
import type { JsonPath } from "../lib/resultLinks";

/** Where a value links to, and what the link says it opens. */
export type LinkOf = (path: JsonPath, value: unknown) => { to: string; title: string } | null;

/**
 * JSON as data, each object and list foldable, and values coloured as SQL
 * results are. A value `linkOf` gives a destination for is a link to it.
 */
export default function JsonView({ value, linkOf }: { value: unknown; linkOf?: LinkOf }) {
	return (
		<Box
			sx={{
				p: 1.5,
				bgcolor: "action.hover",
				borderRadius: 1,
				fontFamily: "monospace",
				fontSize: "0.8125rem",
				lineHeight: 1.5,
				overflowX: "auto",
				whiteSpace: "pre-wrap",
				wordBreak: "break-word",
			}}
		>
			<Node value={value} path={[]} last linkOf={linkOf} />
		</Box>
	);
}

function Node({
	name,
	value,
	path,
	last,
	linkOf,
}: {
	name?: string;
	value: unknown;
	path: JsonPath;
	last: boolean;
	linkOf?: LinkOf;
}) {
	const [folded, setFolded] = useState(false);
	const key =
		name === undefined ? null : (
			<>
				<Box component="span" sx={{ color: "text.primary" }}>
					{JSON.stringify(name)}
				</Box>
				{": "}
			</>
		);
	const comma = last ? "" : ",";

	if (typeof value === "object" && value !== null) {
		const list = Array.isArray(value);
		const entries: [string | number, unknown][] = list
			? value.map((item, index) => [index, item])
			: Object.entries(value);
		const [open, close] = list ? ["[", "]"] : ["{", "}"];
		if (entries.length === 0) {
			return (
				<div>
					{key}
					{open}
					{close}
					{comma}
				</div>
			);
		}
		const toggle = (
			<Box
				component="button"
				type="button"
				aria-expanded={!folded}
				aria-label={`${folded ? "Unfold" : "Fold"}${name === undefined ? "" : ` ${name}`}`}
				onClick={() => setFolded(!folded)}
				sx={{
					p: 0,
					mr: 0.5,
					border: 0,
					background: "none",
					font: "inherit",
					cursor: "pointer",
					color: "text.disabled",
					userSelect: "none",
					"&:hover": { color: "text.primary" },
				}}
			>
				{folded ? "▸" : "▾"}
			</Box>
		);
		if (folded) {
			const count = entries.length;
			return (
				<div>
					{key}
					{toggle}
					{open}{" "}
					<Box component="span" sx={{ color: "text.secondary" }}>
						… {count} {list ? (count === 1 ? "item" : "items") : count === 1 ? "key" : "keys"}
					</Box>{" "}
					{close}
					{comma}
				</div>
			);
		}
		return (
			<div>
				<div>
					{key}
					{toggle}
					{open}
				</div>
				<Box sx={{ pl: "2ch" }}>
					{entries.map(([step, item], index) => (
						<Node
							key={step}
							name={typeof step === "string" ? step : undefined}
							value={item}
							path={[...path, step]}
							last={index === entries.length - 1}
							linkOf={linkOf}
						/>
					))}
				</Box>
				<div>
					{close}
					{comma}
				</div>
			</div>
		);
	}

	return (
		<div>
			{key}
			<Scalar value={value} link={linkOf?.(path, value) ?? null} />
			{comma}
		</div>
	);
}

function Scalar({
	value,
	link,
}: {
	value: unknown;
	link: { to: string; title: string } | null;
}) {
	const text = JSON.stringify(value) ?? String(value);
	if (link) {
		return (
			<Link
				component={RouterLink}
				to={link.to}
				title={link.title}
				color="success.main"
				underline="always"
			>
				{text}
			</Link>
		);
	}
	const color =
		value === null || value === undefined
			? "text.secondary"
			: typeof value === "boolean"
				? "info.main"
				: typeof value === "number"
					? "primary.main"
					: "success.main";
	return (
		<Box component="span" sx={{ color }}>
			{text}
		</Box>
	);
}
