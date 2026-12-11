import {
	getCurseForgeProject,
	getCurseForgeProjectFiles,
	getModrinthProject,
	getModrinthProjectVersions,
} from "#lib/api/cubicApi.js";
import { t } from "#lib/i18n/index.js";
import {
	curseforgeVersionToMarket,
	modrinthVersionToMarket,
	type MarketDependency,
	type MarketProject,
	type MarketVersion,
} from "#lib/types/market.js";
import type { ModDto } from "#lib/types/types.js";
import { fileAlias, projectAlias } from "#lib/utils/marketQuickInstall.js";

export type DependencySource = "modrinth" | "curseforge";

export interface RequiredDependency {
	key: string;
	source: DependencySource;
	projectId: string;
	title: string;
	slug: string | null;
	icon: string | null;
	depth: number;
	installed: boolean;
	version: MarketVersion | null;
	error: string | null;
}

export interface ResolveDependenciesOptions {
	project: MarketProject;
	version: MarketVersion;
	loader: string;
	gameVersion: string;
	installed: ModDto[];
	signal: AbortSignal;
}

interface QueuedDependency {
	dependency: MarketDependency;
	source: DependencySource;
	depth: number;
}

const MAX_DEPENDENCY_DEPTH = 8;
const MAX_DEPENDENCIES = 100;

function dependencyKey(source: DependencySource, projectId: string) {
	return `${source}:${projectId}`;
}

function abortError() {
	return new DOMException("Market closed", "AbortError");
}

function ownerSource(project: MarketProject): DependencySource {
	return project.source === "curseforge" ? "curseforge" : "modrinth";
}

function ownerProjectId(
	project: MarketProject,
	source: DependencySource,
): string {
	return source === "curseforge"
		? (project.curseforgeProjectId ?? project.id)
		: (project.modrinthProjectId ?? project.id);
}

function isCompatible(
	version: MarketVersion,
	loader: string,
	gameVersion: string,
) {
	return (
		version.gameVersions.includes(gameVersion) &&
		(!loader ||
			version.loaders.some(
				(value) => value.toLowerCase() === loader.toLowerCase(),
			))
	);
}

function pickVersion(
	versions: MarketVersion[],
	installedVersionId: string | null | undefined,
	pinnedVersionId: string | null,
): MarketVersion | null {
	// An installed dependency stays as-is; its own dependencies must match
	// the file the user already has, not the newest compatible release.
	const installed = installedVersionId
		? versions.find((version) => version.id === installedVersionId)
		: undefined;
	if (installed) return installed;
	const pinned = pinnedVersionId
		? versions.find((version) => version.id === pinnedVersionId)
		: undefined;
	if (pinned) return pinned;
	return (
		[...versions].sort(
			(a, b) =>
				(Date.parse(b.datePublished) || 0) -
				(Date.parse(a.datePublished) || 0),
		)[0] ?? null
	);
}

function requiredDependencies(version: MarketVersion) {
	return (version.dependencies ?? []).filter(
		(dependency) =>
			dependency.dependencyType === "required" &&
			dependency.projectId !== "",
	);
}

export interface DependencyIdentity {
	source: DependencySource;
	projectId: string;
	slug: string | null;
	title: string;
}

/**
 * A mod can be installed from one provider and required by the other. Matching
 * only source + project id would download a second copy of common libraries
 * such as Fabric API, so fall back to the provider-agnostic slug or name.
 */
export function matchesInstalledDependency(
	mod: ModDto,
	dependency: DependencyIdentity,
): boolean {
	if (
		mod.source === dependency.source &&
		mod.project_id === dependency.projectId
	) {
		return true;
	}
	if (mod.slug && dependency.slug) {
		const installedSlug = projectAlias(mod.slug);
		const dependencySlug = projectAlias(dependency.slug);
		if (installedSlug && installedSlug === dependencySlug) return true;
	}
	// CurseForge files have no slug; their display name is the only cross
	// provider hint left. Exact aliases only: substring matching would treat
	// "Sodium" as satisfied by "Sodium Extra".
	const installedName = projectAlias(mod.name);
	const dependencyName = projectAlias(dependency.title);
	return !!installedName && installedName === dependencyName;
}

function findInstalledDependency(
	installed: ModDto[],
	identity: DependencyIdentity,
	version: MarketVersion | null,
): ModDto | undefined {
	const matched = installed.find((mod) =>
		matchesInstalledDependency(mod, identity),
	);
	if (matched) return matched;
	// Byte-identical content is the strongest signal: the same jar can be
	// published by both providers with different names.
	const sha1 = version?.primaryFileSha1?.toLowerCase();
	if (sha1) {
		const byHash = installed.find(
			(mod) => mod.sha1?.toLowerCase() === sha1,
		);
		if (byHash) return byHash;
	}
	// Metadata can fail while the file list still resolves. The same jar can be
	// named `fabric-api-...+26.3.jar` by one provider and `...-26.3.jar` by the
	// other, so compare the alphanumeric part instead of the raw name.
	const filename = version?.primaryFileName;
	if (!filename) return undefined;
	const alias = fileAlias(filename);
	return installed.find((mod) => fileAlias(mod.filename) === alias);
}

async function resolveModrinthDependency(
	item: QueuedDependency,
	options: ResolveDependenciesOptions,
): Promise<RequiredDependency> {
	const projectId = item.dependency.projectId;
	const [full, versions] = await Promise.all([
		getModrinthProject(projectId, options.signal).catch(() => null),
		getModrinthProjectVersions(
			projectId,
			options.loader,
			options.gameVersion,
			options.signal,
		),
	]);
	if (options.signal.aborted) throw abortError();

	const title = full?.title ?? `Modrinth ${projectId}`;
	const slug = full?.slug ?? null;
	const identity = {
		source: item.source,
		projectId,
		slug,
		title,
	};
	let installed = options.installed.find((mod) =>
		matchesInstalledDependency(mod, identity),
	);
	const mapped = versions
		.map((version) => modrinthVersionToMarket(version))
		.filter((version) =>
			isCompatible(version, options.loader, options.gameVersion),
		);
	const version = pickVersion(
		mapped,
		installed?.version_id,
		item.dependency.versionId,
	);
	installed =
		findInstalledDependency(options.installed, identity, version) ??
		installed;

	return {
		key: dependencyKey(item.source, projectId),
		source: item.source,
		projectId,
		title,
		slug,
		icon: full?.icon_url ?? null,
		depth: item.depth,
		installed: !!installed,
		version,
		error: version ? null : t("market.quickInstall.noCompatibleVersion"),
	};
}

async function resolveCurseForgeDependency(
	item: QueuedDependency,
	options: ResolveDependenciesOptions,
): Promise<RequiredDependency> {
	const projectId = item.dependency.projectId;
	const numericId = Number(projectId);
	if (!Number.isFinite(numericId)) {
		const title = `CurseForge ${projectId}`;
		const installed = options.installed.find((mod) =>
			matchesInstalledDependency(mod, {
				source: item.source,
				projectId,
				slug: null,
				title,
			}),
		);
		return {
			key: dependencyKey(item.source, projectId),
			source: item.source,
			projectId,
			title,
			slug: null,
			icon: null,
			depth: item.depth,
			installed: !!installed,
			version: null,
			error: t("market.quickInstall.noCompatibleVersion"),
		};
	}

	const [full, files] = await Promise.all([
		getCurseForgeProject(numericId, options.signal).catch(() => null),
		getCurseForgeProjectFiles(
			numericId,
			options.loader,
			options.gameVersion,
			options.signal,
		),
	]);
	if (options.signal.aborted) throw abortError();

	const title = full?.name ?? `CurseForge ${projectId}`;
	const slug = full?.slug ?? null;
	const identity = {
		source: item.source,
		projectId,
		slug,
		title,
	};
	let installed = options.installed.find((mod) =>
		matchesInstalledDependency(mod, identity),
	);
	const distributionAllowed = full?.allowModDistribution ?? true;
	const mapped = files
		.filter((file) => file.isAvailable !== false)
		.map((file) =>
			curseforgeVersionToMarket(
				file,
				installed?.version_id ?? undefined,
				installed?.sha1,
				distributionAllowed,
			),
		)
		.filter((version) =>
			isCompatible(version, options.loader, options.gameVersion),
		);
	const version = pickVersion(
		mapped,
		installed?.version_id,
		item.dependency.versionId,
	);
	installed =
		findInstalledDependency(options.installed, identity, version) ??
		installed;

	return {
		key: dependencyKey(item.source, projectId),
		source: item.source,
		projectId,
		title,
		slug,
		icon: full?.logo?.url ?? null,
		depth: item.depth,
		installed: !!installed,
		version,
		error: !version
			? t("market.quickInstall.noCompatibleVersion")
			: !installed && !distributionAllowed
				? t("market.quickInstall.noRedistribution")
				: null,
	};
}

async function resolveDependency(
	item: QueuedDependency,
	options: ResolveDependenciesOptions,
): Promise<RequiredDependency> {
	try {
		return item.source === "curseforge"
			? await resolveCurseForgeDependency(item, options)
			: await resolveModrinthDependency(item, options);
	} catch (cause) {
		if (options.signal.aborted || cause instanceof DOMException)
			throw cause;
		const title = `${item.source === "curseforge" ? "CurseForge" : "Modrinth"} ${item.dependency.projectId}`;
		const installed = options.installed.find((mod) =>
			matchesInstalledDependency(mod, {
				source: item.source,
				projectId: item.dependency.projectId,
				slug: null,
				title,
			}),
		);
		return {
			key: dependencyKey(item.source, item.dependency.projectId),
			source: item.source,
			projectId: item.dependency.projectId,
			title,
			slug: null,
			icon: null,
			depth: item.depth,
			installed: !!installed,
			version: null,
			error: cause instanceof Error ? cause.message : String(cause),
		};
	}
}

export async function resolveRequiredDependencies(
	options: ResolveDependenciesOptions,
): Promise<RequiredDependency[]> {
	const rootSource = ownerSource(options.project);
	const rootKey = dependencyKey(
		rootSource,
		ownerProjectId(options.project, rootSource),
	);
	const seen = new Set([rootKey]);
	const seenAliases = new Set<string>();
	const rootAlias = projectAlias(
		options.project.slug ?? options.project.title,
	);
	if (rootAlias) seenAliases.add(rootAlias);
	const result: RequiredDependency[] = [];
	let frontier: QueuedDependency[] = requiredDependencies(
		options.version,
	).map((dependency) => ({
		dependency,
		source: rootSource,
		depth: 1,
	}));

	while (frontier.length > 0 && result.length < MAX_DEPENDENCIES) {
		const batch: QueuedDependency[] = [];
		for (const item of frontier) {
			const key = dependencyKey(item.source, item.dependency.projectId);
			if (seen.has(key)) continue;
			seen.add(key);
			batch.push(item);
		}
		frontier = [];
		if (batch.length === 0) break;

		const resolved = await Promise.all(
			batch.map((item) => resolveDependency(item, options)),
		);
		if (options.signal.aborted) throw abortError();

		for (const dependency of resolved) {
			// CurseForge occasionally links the same mod under two project ids;
			// keep one entry so the same jar is not downloaded twice.
			const alias = projectAlias(dependency.slug ?? dependency.title);
			if (alias && seenAliases.has(alias)) continue;
			if (alias) seenAliases.add(alias);
			result.push(dependency);
			if (
				!dependency.version ||
				dependency.depth >= MAX_DEPENDENCY_DEPTH
			) {
				continue;
			}
			for (const nested of requiredDependencies(dependency.version)) {
				frontier.push({
					dependency: nested,
					source: dependency.source,
					depth: dependency.depth + 1,
				});
			}
		}
	}

	return result;
}

export function missingRequiredDependencies(
	dependencies: RequiredDependency[],
): RequiredDependency[] {
	return dependencies.filter(
		(dependency) =>
			!dependency.installed && !!dependency.version && !dependency.error,
	);
}

export function hasBlockedDependency(
	dependencies: RequiredDependency[],
): boolean {
	return dependencies.some(
		(dependency) =>
			!dependency.installed &&
			(!dependency.version || !!dependency.error),
	);
}
