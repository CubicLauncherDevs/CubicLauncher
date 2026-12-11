import type { ModDownloadInfo } from "#lib/api/cubicApi.js";
import type { ModDto } from "#lib/types/types.js";
import { t } from "#lib/i18n/index.js";

/** Provider-agnostic key: CurseForge and Modrinth use different slug/id formats. */
export function projectAlias(value: string): string {
	return value.toLowerCase().replace(/[^a-z0-9]/g, "");
}

/** Providers differ in separators (`+` vs `-`) for the same file name. */
export function fileAlias(value: string): string {
	return projectAlias(value.replace(/\.disabled$/i, ""));
}

/**
 * Jar name without its version or loader markers. This is the last identity
 * signal when the same mod comes from both providers at different versions:
 * `fabric-api-0.100.4+1.21.jar` and `fabric-api-0.100.2+1.21.jar` share
 * `fabric-api`.
 */
export function modNameStem(value: string): string {
	const name = value.replace(/\.disabled$/i, "").replace(/\.(jar|zip)$/i, "");
	const withoutVersion = name.replace(/[-_.+ ]?\d.*$/, "");
	const withoutLoader = withoutVersion.replace(
		/[-_.+ ](fabric|forge|neoforge|quilt|liteloader|cauldron|mc)$/i,
		"",
	);
	return projectAlias(withoutLoader);
}

export interface QueueProject {
	project_id: string;
	title: string;
	icon_url?: string | null;
}

export interface QueueEntry {
	source: "modrinth" | "curseforge";
	project: QueueProject;
	file: ModDownloadInfo;
}

/**
 * Builds one download batch and rejects anything that would overwrite a file
 * from another project, either on disk or earlier in the same batch.
 */
export function mergeDownloadQueue(
	entries: QueueEntry[],
	installed: ModDto[],
): ModDownloadInfo[] {
	const queue: ModDownloadInfo[] = [];
	const filenames = new Map<string, string>();
	const projects = new Set<string>();
	const stems = new Map<string, string>();

	for (const { source, project, file } of entries) {
		const filename = fileAlias(file.filename);
		const projectKey = `${source}:${project.project_id}`;
		if (projects.has(projectKey)) continue;
		const stem = modNameStem(file.filename);
		if (stem.length >= 4) {
			const stemProject = stems.get(stem);
			if (stemProject && stemProject !== projectKey) continue;
			stems.set(stem, projectKey);
		}
		const conflict = installed.some(
			(mod) =>
				fileAlias(mod.filename) === filename &&
				!(
					mod.source === source &&
					mod.project_id === project.project_id
				),
		);
		const queuedProject = filenames.get(filename);
		if (conflict || (queuedProject && queuedProject !== projectKey)) {
			throw new Error(
				t("market.quickInstall.fileExists", { name: file.filename }),
			);
		}
		projects.add(projectKey);
		filenames.set(filename, projectKey);
		queue.push({
			...file,
			source,
			project_id: project.project_id,
			projectTitle: project.title,
			iconUrl: project.icon_url ?? undefined,
		});
	}

	return queue;
}

/** Single-mod install: only the selected version, never files already present. */
export function downloadQueue(
	source: "modrinth" | "curseforge",
	project: QueueProject,
	file: ModDownloadInfo,
	installed: ModDto[],
): ModDownloadInfo[] {
	return mergeDownloadQueue([{ source, project, file }], installed);
}
