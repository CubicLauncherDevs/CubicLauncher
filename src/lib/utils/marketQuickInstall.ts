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

	for (const { source, project, file } of entries) {
		const filename = fileAlias(file.filename);
		const projectKey = `${source}:${project.project_id}`;
		if (projects.has(projectKey)) continue;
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
