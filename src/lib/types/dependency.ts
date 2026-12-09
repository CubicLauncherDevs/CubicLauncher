export type DependencySource = "modrinth" | "curseforge";
export type DependencyKind =
	"required" | "optional" | "embedded" | "incompatible";

export interface DependencyRequest {
	source: DependencySource;
	project_id: string;
	version_id: string | null;
	kind: DependencyKind;
}

export interface ResolvedDependency {
	project_id: string;
	version_id: string | null;
	source: DependencySource;
	title: string;
	slug?: string | null;
	icon_url: string | null;
	filename: string;
	download_url: string | null;
	kind: DependencyKind;
	depth: number;
	unresolved_reason?: string | null;
	game_versions?: string[];
	loaders?: string[];
	children: ResolvedDependency[];
}

/** Project that asks for another one, and the version it ends up with. */
export interface DependencyOrigin {
	project_id: string;
	source: DependencySource;
	version_id?: string | null;
}

export type DetectedConflictType =
	"version_mismatch" | "incompatible" | "disabled" | "unresolved";

/** A resolver conflict checked against the installed mods, ready to be shown. */
export interface InstallConflict {
	project_id: string;
	source: DependencySource;
	title: string;
	icon_url?: string | null;
	type: DetectedConflictType;
	/** Blocks the install because the game would fail to load. */
	fatal: boolean;
	/** Projects demanding this one, named by their title. */
	requested_by: DependencyOrigin[];
	/** Readable label of the installed copy: its version or file name. */
	installed_version?: string | null;
	installed_filename?: string | null;
	reason?: string | null;
}

export interface DependencyResolutionResult {
	tree: ResolvedDependency[];
	conflicts: InstallConflict[];
	incompatible?: DependencyOrigin[];
}
