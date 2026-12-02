import { splitPassage } from "./passage";

/** Cells and rows never reorder, so their position is their identity. */
const withIds = <T,>(xs: T[]) => xs.map((value, id) => ({ value, id }));

/**
 * Passage text as it was read: paragraphs keep their line breaks, code is monospace with its
 * indentation, and a table grid is a real table. It is never run through Markdown, since PDF
 * text is full of `*`, `_` and `$` that would be misread.
 */
export function PassageText({ text }: { text: string }) {
	return (
		<div className="flex flex-col gap-2">
			{splitPassage(text).map((s, i) => {
				const key = `${i}-${s.kind}`;
				if (s.kind === "code") {
					return (
						<pre
							key={key}
							className="overflow-x-auto rounded-md bg-muted px-3 py-2 font-mono text-[0.85em] leading-snug"
						>
							{s.text}
						</pre>
					);
				}
				if (s.kind === "table") {
					const [head, ...body] = s.rows;
					return (
						<div key={key} className="overflow-x-auto">
							<table className="border-collapse text-[0.9em]">
								<thead>
									<tr>
										{withIds(head).map(({ value: c, id }) => (
											<th
												key={id}
												className="border border-border px-2 py-1 text-left font-medium"
											>
												{c}
											</th>
										))}
									</tr>
								</thead>
								<tbody>
									{withIds(body).map(({ value: row, id: r }) => (
										<tr key={r}>
											{withIds(row).map(({ value: c, id }) => (
												<td
													key={id}
													className="border border-border px-2 py-1 align-top"
												>
													{c}
												</td>
											))}
										</tr>
									))}
								</tbody>
							</table>
						</div>
					);
				}
				return (
					<p key={key} className="whitespace-pre-wrap">
						{s.text}
					</p>
				);
			})}
		</div>
	);
}
