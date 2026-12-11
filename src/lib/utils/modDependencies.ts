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
import {
	fileAlias,
	modNameStem,
	projectAlias,
} from "#lib/utils/marketQuickInstall.js";
import { findCrossProviderInstalled } from "#lib/utils/providerMapping.js";

export type DependencySource = "modrinth" | "curseforge";
export type DependencyKind = "required" | "optional";

export interface ResolvedDependency {
	key: string;
	source: DependencySource;
	projectId: string;
	title: string;
	slug: string | null;
	icon: string | null;
	depth: number;
	kind: DependencyKind;
	/** Optional dependency whose selection gates this entry, if any. */
	optionalAncestor: string | null;
	installed: boolean;
	disabledFile: string | null;
	version: MarketVersion | null;
	pinnedMismatch: boolean;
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
	kind: DependencyKind;
	optionalAncestor: string | null;
}

const MAX_DEPENDENCY_DEPTH = 8;
const MAX_DEPENDENCIES = 100;
const VERSION_RANK: Record<string, number> = {
	release: 0,
	beta: 1,
	alpha: 2,
};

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

function versionRank(version: MarketVersion) {
	return VERSION_RANK[version.versionType ?? "release"] ?? 0;
}

function sortByPreference(versions: MarketVersion[]) {
	return [...versions].sort(
		(a, b) =>
			versionRank(a) - versionRank(b) ||
			(Date.parse(b.datePublished) || 0) -
				(Date.parse(a.datePublished) || 0),
	);
}

export function pickPreferredVersion(
	versions: MarketVersion[],
	loader: string,
	gameVersion: string,
): MarketVersion | null {
	return (
		sortByPreference(
			versions.filter((version) =>
				isCompatible(version, loader, gameVersion),
			),
		)[0] ?? null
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
	return sortByPreference(versions)[0] ?? null;
}

function dependenciesOf(version: MarketVersion, includeOptional: boolean) {
	return (version.dependencies ?? [])
		.filter(
			(dependency) =>
				dependency.projectId !== "" &&
				(dependency.dependencyType === "required" ||
					(includeOptional &&
						dependency.dependencyType === "optional")),
		)
		.sort(
			(a, b) =>
				Number(a.dependencyType === "optional") -
				Number(b.dependencyType === "optional"),
		);
}

function pinnedMismatch(
	pinnedVersionId: string | null,
	versions: MarketVersion[],
) {
	return (
		!!pinnedVersionId &&
		!versions.some((version) => version.id === pinnedVersionId)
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

function preferredMatch(matches: ModDto[]): ModDto | undefined {
	return matches.find((mod) => mod.enabled) ?? matches[0];
}

function findInstalledDependency(
	installed: ModDto[],
	identity: DependencyIdentity,
	version: MarketVersion | null,
): ModDto | undefined {
	const matched = preferredMatch(
		installed.filter((mod) => matchesInstalledDependency(mod, identity)),
	);
	if (matched) return matched;
	// Byte-identical content is the strongest signal: the same jar can be
	// published by both providers with different names.
	const sha1 = version?.primaryFileSha1?.toLowerCase();
	if (sha1) {
		const byHash = preferredMatch(
			installed.filter((mod) => mod.sha1?.toLowerCase() === sha1),
		);
		if (byHash) return byHash;
	}
	const filename = version?.primaryFileName;
	if (!filename) return undefined;
	// Metadata can fail while the file list still resolves. The same jar can be
	// named `fabric-api-...+26.3.jar` by one provider and `...-26.3.jar` by the
	// other, so compare the alphanumeric part instead of the raw name.
	const alias = fileAlias(filename);
	const byFile = preferredMatch(
		installed.filter((mod) => fileAlias(mod.filename) === alias),
	);
	if (byFile) return byFile;
	// Different versions of the same mod: compare the name without version or
	// loader (`fabric-api-0.100.4+1.21.jar` vs `fabric-api-0.100.2+1.21.jar`).
	const stem = modNameStem(filename);
	if (stem.length < 4) return undefined;
	return preferredMatch(
		installed.filter((mod) => modNameStem(mod.filename) === stem),
	);
}

function findInstalledByVersionHash(
	installed: ModDto[],
	versions: MarketVersion[],
): { mod: ModDto; version: MarketVersion } | undefined {
	const matches: { mod: ModDto; version: MarketVersion }[] = [];
	for (const mod of installed) {
		const sha1 = mod.sha1?.toLowerCase();
		if (!sha1) continue;
		const version = versions.find(
			(candidate) => candidate.primaryFileSha1?.toLowerCase() === sha1,
		);
		if (version) matches.push({ mod, version });
	}
	return matches.find((match) => match.mod.enabled) ?? matches[0];
}

async function matchInstalled(
	installed: ModDto[],
	identity: DependencyIdentity,
	version: MarketVersion | null,
	target: {
		source: DependencySource;
		projectId: string;
		fileHashes?: string[];
	},
): Promise<{
	matched: ModDto | undefined;
	enabled: ModDto | undefined;
	disabledFile: string | null;
}> {
	let matched = findInstalledDependency(installed, identity, version);
	if (!matched?.enabled) {
		const cross = await findCrossProviderInstalled(target, installed);
		if (cross?.enabled || !matched) matched = cross ?? matched;
	}
	return {
		matched,
		enabled: matched?.enabled ? matched : undefined,
		disabledFile: matched && !matched.enabled ? matched.filename : null,
	};
}

async function resolveModrinthDependency(
	item: QueuedDependency,
	options: ResolveDependenciesOptions,
): Promise<ResolvedDependency> {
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
	let installed = preferredMatch(
		options.installed.filter((mod) =>
			matchesInstalledDependency(mod, identity),
		),
	);
	const mapped = versions
		.map((version) => modrinthVersionToMarket(version))
		.filter((version) =>
			isCompatible(version, options.loader, options.gameVersion),
		);
	const hashMatch = findInstalledByVersionHash(options.installed, mapped);
	if (!installed && hashMatch) installed = hashMatch.mod;
	const installedVersion =
		hashMatch?.version ??
		mapped.find((version) => version.id === installed?.version_id);
	const version = pickVersion(
		mapped,
		installedVersion?.id,
		item.dependency.versionId,
	);
	const match = await matchInstalled(options.installed, identity, version, {
		source: item.source,
		projectId,
	});

	return {
		key: dependencyKey(item.source, projectId),
		source: item.source,
		projectId,
		title,
		slug,
		icon: full?.icon_url ?? null,
		depth: item.depth,
		kind: item.kind,
		optionalAncestor: item.optionalAncestor,
		installed: !!match.enabled,
		disabledFile: match.disabledFile,
		version,
		pinnedMismatch: pinnedMismatch(item.dependency.versionId, mapped),
		error: version ? null : t("market.quickInstall.noCompatibleVersion"),
	};
}

async function resolveCurseForgeDependency(
	item: QueuedDependency,
	options: ResolveDependenciesOptions,
): Promise<ResolvedDependency> {
	const projectId = item.dependency.projectId;
	const numericId = Number(projectId);
	if (!Number.isFinite(numericId)) {
		const title = `CurseForge ${projectId}`;
		const matched = preferredMatch(
			options.installed.filter((mod) =>
				matchesInstalledDependency(mod, {
					source: item.source,
					projectId,
					slug: null,
					title,
				}),
			),
		);
		return {
			key: dependencyKey(item.source, projectId),
			source: item.source,
			projectId,
			title,
			slug: null,
			icon: null,
			depth: item.depth,
			kind: item.kind,
			optionalAncestor: item.optionalAncestor,
			installed: !!matched?.enabled,
			disabledFile: matched && !matched.enabled ? matched.filename : null,
			version: null,
			pinnedMismatch: false,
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
	let installed = preferredMatch(
		options.installed.filter((mod) =>
			matchesInstalledDependency(mod, identity),
		),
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
	const hashMatch = findInstalledByVersionHash(options.installed, mapped);
	if (!installed && hashMatch) installed = hashMatch.mod;
	const installedVersion =
		hashMatch?.version ??
		mapped.find((version) => version.id === installed?.version_id);
	const version = pickVersion(
		mapped,
		installedVersion?.id,
		item.dependency.versionId,
	);
	const match = await matchInstalled(options.installed, identity, version, {
		source: item.source,
		projectId,
		fileHashes: files.flatMap((file) =>
			(file.hashes ?? [])
				.filter((hash) => hash.algo === 1)
				.map((hash) => hash.value),
		),
	});

	return {
		key: dependencyKey(item.source, projectId),
		source: item.source,
		projectId,
		title,
		slug,
		icon: full?.logo?.url ?? null,
		depth: item.depth,
		kind: item.kind,
		optionalAncestor: item.optionalAncestor,
		installed: !!match.enabled,
		disabledFile: match.disabledFile,
		version,
		pinnedMismatch: pinnedMismatch(item.dependency.versionId, mapped),
		error: !version
			? t("market.quickInstall.noCompatibleVersion")
			: !match.enabled && !match.matched && !distributionAllowed
				? t("market.quickInstall.noRedistribution")
				: null,
	};
}

async function resolveDependency(
	item: QueuedDependency,
	options: ResolveDependenciesOptions,
): Promise<ResolvedDependency> {
	try {
		return item.source === "curseforge"
			? await resolveCurseForgeDependency(item, options)
			: await resolveModrinthDependency(item, options);
	} catch (cause) {
		if (options.signal.aborted || cause instanceof DOMException)
			throw cause;
		const title = `${item.source === "curseforge" ? "CurseForge" : "Modrinth"} ${item.dependency.projectId}`;
		const matched = preferredMatch(
			options.installed.filter((mod) =>
				matchesInstalledDependency(mod, {
					source: item.source,
					projectId: item.dependency.projectId,
					slug: null,
					title,
				}),
			),
		);
		return {
			key: dependencyKey(item.source, item.dependency.projectId),
			source: item.source,
			projectId: item.dependency.projectId,
			title,
			slug: null,
			icon: null,
			depth: item.depth,
			kind: item.kind,
			optionalAncestor: item.optionalAncestor,
			installed: !!matched?.enabled,
			disabledFile: matched && !matched.enabled ? matched.filename : null,
			version: null,
			pinnedMismatch: false,
			error: cause instanceof Error ? cause.message : String(cause),
		};
	}
}

export async function resolveModDependencies(
	options: ResolveDependenciesOptions,
): Promise<ResolvedDependency[]> {
	const rootSource = ownerSource(options.project);
	const rootKey = dependencyKey(
		rootSource,
		ownerProjectId(options.project, rootSource),
	);
	const seen = new Set([rootKey]);
	const seenAliases = new Set<string>();
	const seenStems = new Set<string>();
	const rootAlias = projectAlias(
		options.project.slug ?? options.project.title,
	);
	if (rootAlias) seenAliases.add(rootAlias);
	const rootStem = modNameStem(options.version.primaryFileName);
	if (rootStem.length >= 4) seenStems.add(rootStem);
	const result: ResolvedDependency[] = [];
	let frontier: QueuedDependency[] = dependenciesOf(
		options.version,
		true,
	).map((dependency) => ({
		dependency,
		source: rootSource,
		depth: 1,
		kind:
			dependency.dependencyType === "optional" ? "optional" : "required",
		optionalAncestor: null,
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
			const stem = dependency.version
				? modNameStem(dependency.version.primaryFileName)
				: "";
			if (stem.length >= 4 && seenStems.has(stem)) continue;
			if (stem.length >= 4) seenStems.add(stem);
			result.push(dependency);
			if (
				!dependency.version ||
				dependency.depth >= MAX_DEPENDENCY_DEPTH
			) {
				continue;
			}
			const optionalAncestor =
				dependency.optionalAncestor ??
				(dependency.kind === "optional" ? dependency.key : null);
			for (const nested of dependenciesOf(dependency.version, false)) {
				frontier.push({
					dependency: nested,
					source: dependency.source,
					depth: dependency.depth + 1,
					kind: "required",
					optionalAncestor,
				});
			}
		}
	}

	return result;
}

export function isDependencySelected(
	dependency: ResolvedDependency,
	selectedOptionals: ReadonlySet<string>,
): boolean {
	if (dependency.kind === "optional") {
		return selectedOptionals.has(dependency.key);
	}
	return (
		!dependency.optionalAncestor ||
		selectedOptionals.has(dependency.optionalAncestor)
	);
}

export function selectedMissingDependencies(
	dependencies: ResolvedDependency[],
	selectedOptionals: ReadonlySet<string>,
): ResolvedDependency[] {
	return dependencies.filter(
		(dependency) =>
			isDependencySelected(dependency, selectedOptionals) &&
			!dependency.installed &&
			!dependency.disabledFile &&
			!!dependency.version &&
			!dependency.error,
	);
}

export function hasBlockedDependency(
	dependencies: ResolvedDependency[],
	selectedOptionals: ReadonlySet<string>,
): boolean {
	return dependencies.some(
		(dependency) =>
			isDependencySelected(dependency, selectedOptionals) &&
			!dependency.installed &&
			(!dependency.version ||
				!!dependency.error ||
				!!dependency.disabledFile),
	);
}

export function needsDependencyPrompt(dependencies: ResolvedDependency[]) {
	return dependencies.some((dependency) => !dependency.installed);
}
