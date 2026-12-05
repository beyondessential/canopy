import { Box, Link } from "@mui/material";
import { Fragment, useState } from "react";
import { Link as RouterLink } from "react-router-dom";
import type { JsonPath } from "../lib/resultLinks";

/** Where a value links to, and what the link says it opens. */
export type LinkOf = (path: JsonPath, value: unknown) => { to: string; title: string } | null;

/**
 * JSON as data, each object and list foldable, and values coloured as SQL
 * results are. A value `linkOf` gives a destination for is a link to it. In a
 * list of records, every record after the first starts folded to a line
 * previewing its first fields, which also keeps a long list cheap to show.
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
				// Styled here once rather than per value, as a result can hold
				// thousands of them.
				"& .json-in": { pl: "2ch" },
				"& .json-key": { color: "text.primary" },
				"& .json-count, & .json-null": { color: "text.secondary" },
				"& .json-bool": { color: "info.main" },
				"& .json-num": { color: "primary.main" },
				"& .json-str": { color: "success.main" },
				"& .json-fold": {
					p: 0,
					mr: 0.5,
					border: 0,
					background: "none",
					font: "inherit",
					cursor: "pointer",
					color: "text.disabled",
					userSelect: "none",
					"&:hover": { color: "text.primary" },
				},
			}}
		>
			<Node value={value} path={[]} last linkOf={linkOf} />
		</Box>
	);
}

/** How many of a folded record's leading fields its line previews. */
const PREVIEWED = 2;

function isRecord(value: unknown): value is Record<string, unknown> {
	return typeof value === "object" && value !== null && !Array.isArray(value);
}

function Node({
	name,
	value,
	path,
	last,
	linkOf,
	startFolded = false,
}: {
	name?: string;
	value: unknown;
	path: JsonPath;
	last: boolean;
	linkOf?: LinkOf;
	startFolded?: boolean;
}) {
	const [folded, setFolded] = useState(startFolded);
	const key =
		name === undefined ? null : (
			<>
				<span className="json-key">{JSON.stringify(name)}</span>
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
			<button
				type="button"
				className="json-fold"
				aria-expanded={!folded}
				aria-label={`${folded ? "Unfold" : "Fold"}${name === undefined ? "" : ` ${name}`}`}
				onClick={() => setFolded(!folded)}
			>
				{folded ? "▸" : "▾"}
			</button>
		);
		if (folded) {
			const count = entries.length;
			const previewed: [string | number, unknown][] = [];
			if (!list) {
				for (const entry of entries) {
					if (previewed.length === PREVIEWED) break;
					if (typeof entry[1] === "object" && entry[1] !== null) break;
					previewed.push(entry);
				}
			}
			const rest = count - previewed.length;
			return (
				<div>
					{key}
					{toggle}
					{open}{" "}
					{previewed.map(([step, item], index) => (
						<Fragment key={step}>
							{index > 0 && ", "}
							<span className="json-key">{JSON.stringify(step)}</span>
							{": "}
							<Scalar value={item} link={linkOf?.([...path, step], item) ?? null} />
						</Fragment>
					))}
					{previewed.length === 0 ? (
						<span className="json-count">
							… {count} {list ? (count === 1 ? "item" : "items") : count === 1 ? "key" : "keys"}
						</span>
					) : (
						rest > 0 && (
							<>
								{", "}
								<span className="json-count">… {rest} more</span>
							</>
						)
					)}{" "}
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
				<div className="json-in">
					{entries.map(([step, item], index) => (
						<Node
							key={step}
							name={typeof step === "string" ? step : undefined}
							value={item}
							path={[...path, step]}
							last={index === entries.length - 1}
							linkOf={linkOf}
							startFolded={list && index > 0 && isRecord(item)}
						/>
					))}
				</div>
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
	const kind =
		value === null || value === undefined
			? "json-null"
			: typeof value === "boolean"
				? "json-bool"
				: typeof value === "number"
					? "json-num"
					: "json-str";
	return <span className={kind}>{text}</span>;
}
