import { useEffect, useState } from "react";
import type { ApiState } from "../api";

/** How soon to read again after a read that failed, while there is no answer. */
const RETRY_MS = 3_000;

export interface RetriedAnswer<T> {
	/** The last answer read, kept through any later failure, or `undefined`
	 * until the first read answers. */
	answer: { value: T } | undefined;
	/** The last failure, held until the next read answers so it doesn't
	 * flicker with each retry. */
	error: Error | null;
}

/**
 * A read whose answer the whole session relies on (the caller's level, their
 * homepage). One blip must not leave the interface without it, so a failed
 * read is retried until it answers, and an answer once given is kept: a later
 * failure never withdraws it.
 *
 * `read` is a `useApi` result; its `reload` re-reads.
 */
export function useRetriedAnswer<T>(
	read: ApiState<T> & { reload: () => void },
): RetriedAnswer<T> {
	const { reload } = read;
	const data = read.status === "ok" ? read.data : undefined;
	const failure = read.status === "error" ? read.error : null;
	const answered = read.status === "ok";

	const [answer, setAnswer] = useState<{ value: T } | undefined>(undefined);
	const [error, setError] = useState<Error | null>(null);
	useEffect(() => {
		if (answered) {
			setAnswer({ value: data as T });
			setError(null);
		}
	}, [answered, data]);
	useEffect(() => {
		if (failure) setError(failure);
	}, [failure]);

	// The deps are stable values, not the per-render `read` object, which
	// would let any re-render above clear the pending timer before it fires.
	// Re-reading flips the status to loading first, so this re-arms itself on
	// each failure in turn.
	useEffect(() => {
		if (!failure || answer !== undefined) return;
		const id = window.setTimeout(reload, RETRY_MS);
		return () => window.clearTimeout(id);
	}, [failure, answer, reload]);

	return { answer, error };
}
