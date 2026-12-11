import type {
	CurseForgeFile,
	CurseForgeFileDependency,
	CurseForgeProject,
	InstanceDto,
	ModDto,
	ModrinthDependency,
	ModrinthProject,
	ModrinthProjectFull,
	ModrinthVersion,
} from "./types";

export type MarketSource = "local" | "modrinth" | "curseforge";
export type ContentType = "mods" | "resourcepacks" | "shaderpacks";

export interface MarketProject {
	id: string;
	title: string;
	description: string;
	author: string;
	icon: string | null;
	source: MarketSource;
	downloadCount: number;
	followerCount?: number;
	slug?: string;

	// Local-specific data
	installed?: ModDto;
	modrinthProjectId?: string;
	modrinthVersionId?: string;
	curseforgeProjectId?: string;
	curseforgeVersionId?: string;

	// UI state, not persisted
	installedVersion?: string;
	hasUpdate?: boolean;
	disabled?: boolean;
	hasRemoteData?: boolean;
	redistributionAllowed?: boolean;
}

export interface MarketVersion {
	versionType?: "release" | "beta" | "alpha";
	id: string;
	name: string;
	versionNumber: string;
	datePublished: string;
	loaders: string[];
	gameVersions: string[];
	isInstalled: boolean;
	primaryFileUrl: string;
	primaryFileName: string;
	primaryFileSha1?: string;
	/** CurseForge keeps the file off the CDN when the author forbids redistribution. */
	redistributionAllowed: boolean;
	dependencies: MarketDependency[];
}

export interface MarketDependency {
	projectId: string;
	versionId: string | null;
	dependencyType: string;
}

export interface MarketDetailData {
	project: MarketProject;
	fullProject?: ModrinthProjectFull;
	versions: MarketVersion[];
	selectedVersion: MarketVersion | null;
	loading: boolean;
	error: string | null;
}

export function modrinthProjectToMarket(
	project: ModrinthProject,
): MarketProject {
	return {
		id: project.project_id,
		title: project.title,
		description: project.description,
		author: project.author,
		icon: project.icon_url,
		source: "modrinth",
		modrinthProjectId: project.project_id,
		downloadCount: project.downloads,
		slug: project.slug,
	};
}

export function curseforgeProjectToMarket(
	project: CurseForgeProject,
): MarketProject {
	return {
		id: String(project.id),
		title: project.name,
		description: project.summary,
		author: project.authors.map((a) => a.name).join(", "),
		icon: project.logo?.url ?? null,
		source: "curseforge",
		curseforgeProjectId: String(project.id),
		downloadCount: project.downloadCount,
		slug: project.slug,
	};
}

function normalizeCurseForgeLoader(value: string): string {
	const lower = value.toLowerCase().replace(/^modloader[-_]?/, "");
	if (lower.includes("neoforge")) return "neoforge";
	if (lower.includes("forge")) return "forge";
	if (lower.includes("fabric")) return "fabric";
	if (lower.includes("quilt")) return "quilt";
	return lower.replace(/[-_]/g, "");
}

const CURSEFORGE_LOADERS = new Set([
	"forge",
	"neoforge",
	"fabric",
	"quilt",
	"liteloader",
	"cauldron",
]);

function extractCurseForgeLoaders(file: CurseForgeFile): string[] {
	const fromField = file.modLoaders ?? [];
	if (fromField.length > 0) {
		return fromField.map(normalizeCurseForgeLoader);
	}
	return file.gameVersions
		.filter((gv) => CURSEFORGE_LOADERS.has(gv.toLowerCase()))
		.map(normalizeCurseForgeLoader);
}

export function curseforgeDependencyToMarket(
	dep: CurseForgeFileDependency,
): MarketDependency | null {
	const dependencyType =
		dep.relationType === 2
			? "optional"
			: dep.relationType === 3
				? "required"
				: dep.relationType === 5
					? "incompatible"
					: null;
	if (!dependencyType || dep.modId == null) return null;
	return {
		projectId: String(dep.modId),
		versionId: dep.fileId != null ? String(dep.fileId) : null,
		dependencyType,
	};
}

export function curseforgeVersionToMarket(
	file: CurseForgeFile,
	installedFileId?: string | number,
	installedSha1?: string,
	distributionAllowed = true,
): MarketVersion {
	return {
		id: String(file.id),
		name: file.fileName,
		versionNumber: file.fileName,
		datePublished: file.fileDate,
		versionType:
			file.releaseType === 1
				? "release"
				: file.releaseType === 2
					? "beta"
					: "alpha",
		loaders: extractCurseForgeLoaders(file),
		gameVersions: file.gameVersions,
		isInstalled:
			installedSha1 && file.hashes?.some((hash) => hash.algo === 1)
				? file.hashes.some(
						(hash) =>
							hash.algo === 1 &&
							hash.value.toLowerCase() ===
								installedSha1.toLowerCase(),
					)
				: installedFileId !== undefined &&
					file.id === Number(installedFileId),
		primaryFileUrl: file.downloadUrl ?? "",
		primaryFileName: file.fileName,
		primaryFileSha1: file.hashes?.find((hash) => hash.algo === 1)?.value,
		redistributionAllowed: distributionAllowed,
		dependencies: file.dependencies.flatMap((dep) => {
			const mapped = curseforgeDependencyToMarket(dep);
			return mapped ? [mapped] : [];
		}),
	};
}

export function localModToMarket(mod: ModDto): MarketProject {
	const source: MarketSource = (mod.source as MarketSource) ?? "local";

	return {
		id: `local-${mod.filename}`,
		title: mod.name,
		description: mod.description ?? "",
		author: mod.authors?.join(", ") ?? "",
		icon: mod.icon,
		source,
		downloadCount: 0,
		installed: mod,
		modrinthProjectId:
			source === "modrinth" ? (mod.project_id ?? undefined) : undefined,
		modrinthVersionId:
			source === "modrinth" ? (mod.version_id ?? undefined) : undefined,
		curseforgeProjectId:
			source === "curseforge" ? (mod.project_id ?? undefined) : undefined,
		curseforgeVersionId:
			source === "curseforge" ? (mod.version_id ?? undefined) : undefined,
		disabled: !mod.enabled,
		hasRemoteData: source !== "local",
		slug: mod.slug ?? undefined,
		redistributionAllowed: mod.redistribution_allowed,
	};
}

export function getMarketProjectId(project: MarketProject): string {
	return (
		project.modrinthProjectId ?? project.curseforgeProjectId ?? project.id
	);
}

export function isMarketProjectInstalled(project: MarketProject): boolean {
	return !!project.installed;
}

export function parseInstanceVersion(instance: InstanceDto): {
	loader: string;
	gameVersion: string;
} {
	const version = instance.version;
	const lower = version.toLowerCase();

	if (lower.startsWith("fabric-loader-")) {
		const lastDash = version.lastIndexOf("-");
		const gameVersion =
			lastDash !== -1 ? version.slice(lastDash + 1) : version;
		return { loader: "fabric", gameVersion };
	}

	if (lower.startsWith("quilt-loader-")) {
		const lastDash = version.lastIndexOf("-");
		const gameVersion =
			lastDash !== -1 ? version.slice(lastDash + 1) : version;
		return { loader: "quilt", gameVersion };
	}

	if (lower.includes("-forge-")) {
		const idx = lower.indexOf("-forge-");
		return { loader: "forge", gameVersion: version.slice(0, idx) };
	}

	if (lower.includes("-neoforge-")) {
		const idx = lower.indexOf("-neoforge-");
		return { loader: "neoforge", gameVersion: version.slice(0, idx) };
	}

	// OptiFine installs often encode the MC version as
	// "Minecraft <mcVersion>-OptiFine_<...>" or "<mcVersion>-OptiFine_<...>".
	// Normalize to the plain MC version so external APIs like Modrinth work.
	if (lower.includes("-optifine_")) {
		const idx = lower.indexOf("-optifine_");
		const before = version.slice(0, idx);
		const gameVersion = before.replace(/^Minecraft\s+/i, "");
		return { loader: "optifine", gameVersion };
	}

	return { loader: instance.loader.toLowerCase(), gameVersion: version };
}

export function modrinthVersionToMarket(
	version: ModrinthVersion,
	installedVersionId?: string,
	installedSha1?: string,
): MarketVersion {
	const primaryFile =
		version.files.find((f) => f.primary) ?? version.files[0];

	return {
		id: version.id,
		name: version.name,
		versionNumber: version.version_number,
		datePublished: version.date_published,
		versionType:
			version.version_type === "alpha"
				? "alpha"
				: version.version_type === "beta"
					? "beta"
					: "release",
		loaders: version.loaders,
		gameVersions: version.game_versions,
		isInstalled: installedSha1
			? version.files.some(
					(file) =>
						file.hashes?.sha1?.toLowerCase() ===
						installedSha1.toLowerCase(),
				)
			: version.id === installedVersionId,
		primaryFileUrl: primaryFile?.url ?? "",
		primaryFileName: primaryFile?.filename ?? "",
		primaryFileSha1: primaryFile?.hashes?.sha1,
		redistributionAllowed: true,
		dependencies: (version.dependencies ?? []).map(
			modrinthDependencyToMarket,
		),
	};
}

export function modrinthDependencyToMarket(
	dep: ModrinthDependency,
): MarketDependency {
	return {
		projectId: dep.project_id ?? "",
		versionId: dep.version_id,
		dependencyType: dep.dependency_type,
	};
}
