import type { ModVersionRef } from "#lib/api/modVersionsApi.js";
import type { MarketVersion } from "#lib/types/market.js";
import type { ModDto } from "#lib/types/types.js";

export function canUpdateOwnMod(
	mod?: ModDto,
): mod is ModDto & { source: ModVersionRef["source"]; project_id: string } {
	return (
		!!mod &&
		mod.pack_name == null &&
		!mod.pack_locked &&
		!!mod.project_id &&
		!!mod.sha1 &&
		(mod.source === "modrinth" || mod.source === "curseforge")
	);
}

/** Follow the same release channel as the detail view and never downgrade a known version. */
export function latestModUpdate(
	versions: MarketVersion[],
	loader: string,
	gameVersion: string,
) {
	const compatible = versions.filter(
		(version) =>
			version.gameVersions.includes(gameVersion) &&
			version.loaders.some(
				(value) => value.toLowerCase() === loader.toLowerCase(),
			),
	);
	const current = compatible.find((version) => version.isInstalled);
	const candidates = compatible.filter(
		(version) =>
			!version.versionType ||
			version.versionType === "release" ||
			version.versionType === current?.versionType,
	);
	const latest = candidates.sort(
		(a, b) =>
			(Date.parse(b.datePublished) || 0) -
			(Date.parse(a.datePublished) || 0),
	)[0];
	if (!latest) return { status: "skipped" as const, version: null };
	if (
		latest.isInstalled ||
		(current &&
			Date.parse(latest.datePublished) <=
				Date.parse(current.datePublished))
	) {
		return { status: "current" as const, version: null };
	}
	return { status: "update" as const, version: latest };
}
