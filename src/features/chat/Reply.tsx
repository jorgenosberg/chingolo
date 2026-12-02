import { code } from "@streamdown/code";
import { createMathPlugin } from "@streamdown/math";
import { useMemo } from "react";
import { Streamdown } from "streamdown";
import { citeComponents, citePlugins, citeTags } from "./citations";
import { normalizeMath } from "./normalizeMath";

// Single-dollar math is off by default in the plugin, but the prompts ask the model for `$...$`.
const plugins = {
	math: createMathPlugin({ singleDollarTextMath: true }),
	code,
};

/** A model reply as Markdown with math, code and citation chips. Wrap in a `CiteProvider`. */
export function Reply({
	text,
	streaming,
}: {
	text: string;
	streaming?: boolean;
}) {
	const body = useMemo(() => normalizeMath(text), [text]);
	return (
		<Streamdown
			plugins={plugins}
			remarkPlugins={citePlugins}
			components={citeComponents}
			allowedTags={citeTags}
			isAnimating={streaming}
		>
			{body}
		</Streamdown>
	);
}
