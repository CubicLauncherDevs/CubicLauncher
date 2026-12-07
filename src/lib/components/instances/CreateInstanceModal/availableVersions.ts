import {
	getAvailableVersions,
	getFabricVersions,
	getLoaderVersionCatalog,
	getQuiltVersions,
} from "#lib/api/cubicApi.js";
import {
	catalogToGrouped,
	compareVersions,
	type GroupedLoaderVersions,
} from "#lib/components/layout/VersionDownloader/versionCatalog.js";

export async function getSelectionCatalog(
	loader: string,
	{
		showSnapshots,
		showAlpha,
	}: { showSnapshots: boolean; showAlpha: boolean },
): Promise<GroupedLoaderVersions> {
	// Forge, NeoForge y OptiFine llegan ya agrupados y ordenados por Rust.
	if (loader === "forge" || loader === "neoforge" || loader === "optifine") {
		return catalogToGrouped(await getLoaderVersionCatalog(loader));
	}
	const gameVersions =
		loader === "vanilla"
			? (await getAvailableVersions())
					.filter(
						(v) =>
							(showSnapshots || v.type !== "snapshot") &&
							(showAlpha ||
								(v.type !== "old_alpha" &&
									v.type !== "old_beta")),
					)
					.map((v) => v.id)
			: (
					await (loader === "fabric"
						? getFabricVersions()
						: getQuiltVersions())
				)
					.filter((v) => v.stable && v.version)
					.map((v) => v.version)
					.sort(compareVersions);
	return { byGame: new Map(), gameVersions, stableGameVersions: [] };
}
