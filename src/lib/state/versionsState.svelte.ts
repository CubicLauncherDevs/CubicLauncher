import { getInstalledVersions } from "#lib/api/cubicApi.js";
import {
	getInstalledMcVersions,
	getInstalledLoaderVersions,
} from "#lib/utils/versionUtils.js";

export interface McVersions {
	vanilla: Set<string>;
	fabric: Set<string>;
	forge: Set<string>;
	neoforge: Set<string>;
	quilt: Set<string>;
	optifine: Set<string>;
}

export type LoaderVersions = Map<string, Set<string>>;

let rawVersions = $state.raw<string[] | null>(null);
let mcVersions = $state.raw<McVersions | null>(null);
let loaderVersions = $state.raw<LoaderVersions | null>(null);
let loading = $state(false);
let loaded = $state(false);
let error = $state<string | null>(null);

export const versionsState = {
	get rawVersions() {
		return rawVersions;
	},
	get mcVersions() {
		return mcVersions;
	},
	get loaderVersions() {
		return loaderVersions;
	},
	get loading() {
		return loading;
	},
	get loaded() {
		return loaded;
	},
	get error() {
		return error;
	},
};

let loadPromise: Promise<void> | null = null;
let revision = 0;

export async function loadInstalledVersions(force = false): Promise<void> {
	if (force) invalidateInstalledVersions();
	if (loading) {
		return loadPromise ?? Promise.resolve();
	}
	if (loaded && !force) {
		return Promise.resolve();
	}

	loading = true;
	error = null;

	loadPromise = (async () => {
		try {
			// An install may finish during a scan. Coalesce refreshes into a
			// trailing scan instead of publishing an already outdated result.
			while (true) {
				const requestedRevision = revision;
				const raw = await getInstalledVersions();
				if (requestedRevision !== revision) continue;
				rawVersions = raw;
				mcVersions = getInstalledMcVersions(raw);
				loaderVersions = getInstalledLoaderVersions(raw);
				loaded = true;
				break;
			}
		} catch (e) {
			error = e instanceof Error ? e.message : String(e);
			loaded = false;
		} finally {
			loading = false;
			loadPromise = null;
		}
	})();

	return loadPromise;
}

export function invalidateInstalledVersions(): void {
	revision++;
	loaded = false;
}

export function isVersionInstalled(versionId: string): boolean {
	return rawVersions ? rawVersions.includes(versionId) : false;
}
