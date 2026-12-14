import { getModrinthVersionsByHashes } from "#lib/api/cubicApi.js";
import type { ModDto } from "#lib/types/types.js";

const MAX_CACHE_ENTRIES = 1024;
const curseforgeToModrinth = new Map<string, string>();
const hashToModrinth = new Map<string, string | null>();

function cacheSet<K, V>(cache: Map<K, V>, key: K, value: V): void {
	cache.delete(key);
	cache.set(key, value);
	while (cache.size > MAX_CACHE_ENTRIES) {
		const oldest = cache.keys().next().value;
		if (oldest === undefined) break;
		cache.delete(oldest);
	}
}

function validSha1(value: string | null | undefined): string | null {
	const hash = value?.toLowerCase();
	return hash && /^[a-f0-9]{40}$/.test(hash) ? hash : null;
}

async function lookupHashes(hashes: string[]): Promise<void> {
	const missing = [
		...new Set(
			hashes
				.map(validSha1)
				.filter((hash): hash is string => !!hash)
				.filter((hash) => !hashToModrinth.has(hash)),
		),
	];
	if (missing.length === 0) return;

	const result = await getModrinthVersionsByHashes(missing).catch(() => null);
	if (!result) return;
	for (const hash of missing) {
		cacheSet(hashToModrinth, hash, result[hash]?.project_id ?? null);
	}
}

async function curseforgeProjectForHashes(
	curseforgeProjectId: string,
	fileHashes: string[],
): Promise<string | null> {
	const cached = curseforgeToModrinth.get(curseforgeProjectId);
	if (cached) return cached;

	const hashes = fileHashes
		.map(validSha1)
		.filter((hash): hash is string => !!hash)
		.slice(0, 20);
	await lookupHashes(hashes);
	for (const hash of hashes) {
		const projectId = hashToModrinth.get(hash);
		if (projectId) {
			cacheSet(curseforgeToModrinth, curseforgeProjectId, projectId);
			return projectId;
		}
	}
	return null;
}

/**
 * Finds an installed copy of a dependency published under the other provider.
 * The canonical key is the Modrinth project id: CurseForge files and installed
 * files are mapped through Modrinth's hash lookup, so renamed jars and
 * different versions still match.
 */
export async function findCrossProviderInstalled(
	target: {
		source: "modrinth" | "curseforge";
		projectId: string;
		fileHashes?: string[];
	},
	installed: ModDto[],
): Promise<ModDto | undefined> {
	const targetModrinthId =
		target.source === "modrinth"
			? target.projectId
			: await curseforgeProjectForHashes(
					target.projectId,
					target.fileHashes ?? [],
				);
	if (!targetModrinthId) return undefined;

	await lookupHashes(
		installed
			.filter((mod) => mod.source !== "modrinth")
			.map((mod) => mod.sha1),
	);
	const matches = installed.filter((mod) => {
		if (mod.source === "modrinth") {
			return mod.project_id === targetModrinthId;
		}
		const hash = validSha1(mod.sha1);
		return !!hash && hashToModrinth.get(hash) === targetModrinthId;
	});
	return matches.find((mod) => mod.enabled) ?? matches[0];
}
