import { expect, test } from "bun:test";
import { readFileSync } from "node:fs";

// The inventory is read natively by the resolver; a Rust type that stops
// matching the payload would deserialize as "no installed mods" without error.
function body(path, pattern) {
	const source = readFileSync(path, "utf8");
	const match = source.match(pattern);
	if (!match) throw new Error(`No se encontró el tipo en ${path}`);
	return match[1];
}

function fields(body) {
	return body
		.split("\n")
		.map(
			(line) =>
				line.match(/^\s*(?:pub )?(\w+)\??:/)?.[1]
					?.replace(/^conflict_type$/, "type"),
		)
		.filter(Boolean)
		.sort();
}

const front = body(
	"src/lib/types/dependency.ts",
	/interface InstallConflict \{([^}]*)\}/,
);
const rust = body(
	"src-tauri/src/services/dependency_resolver.rs",
	/pub struct InstallConflict \{([^}]*)\}/,
);

test("InstallConflict has the same fields in the frontend and in Rust", () => {
	expect(fields(rust)).toEqual(fields(front));
});

test("Rust serializes the conflict kind as `type`", () => {
	expect(rust).toContain('#[serde(rename = "type")]');
});
