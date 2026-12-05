import CheckIcon from "@mui/icons-material/Check";
import ContentCopyIcon from "@mui/icons-material/ContentCopy";
import { IconButton, Tooltip } from "@mui/material";
import { useState } from "react";

/** A button copying `text` to the clipboard, saying so for a moment once it
 * has. `label` names what it copies, such as "Copy result". */
export default function CopyButton({ text, label }: { text: string; label: string }) {
	const [copied, setCopied] = useState(false);
	const onCopy = async () => {
		try {
			await navigator.clipboard.writeText(text);
			setCopied(true);
			window.setTimeout(() => setCopied(false), 2000);
		} catch {
			/* clipboard may be unavailable; ignore */
		}
	};
	return (
		<Tooltip title={copied ? "Copied" : label}>
			<IconButton size="small" aria-label={label} onClick={onCopy}>
				{copied ? <CheckIcon fontSize="inherit" /> : <ContentCopyIcon fontSize="inherit" />}
			</IconButton>
		</Tooltip>
	);
}
