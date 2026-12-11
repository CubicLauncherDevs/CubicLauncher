import type { ModDownloadInfo } from "#lib/api/cubicApi.js";
import type { ModDto } from "#lib/types/types.js";
import { t } from "#lib/i18n/index.js";

/** Provider-agnostic key: CurseForge and Modrinth use different slug/id formats. */
export function projectAlias(value: string): string {
	return value.toLowerCase().replace(/[^a-z0-9]/g, "");
}

/** Single-mod install: only the selected version, never files already present. */
export function downloadQueue(
	source: "modrinth" | "curseforge",
	project: { project_id: string; title: string; icon_url?: string | null },
	file: ModDownloadInfo,
	installed: ModDto[],
): ModDownloadInfo[] {
	const filename = file.filename.toLowerCase();
	if (
		installed.some(
			(mod) =>
				mod.filename.replace(/\.disabled$/i, "").toLowerCase() ===
					filename &&
				!(
					mod.source === source &&
					mod.project_id === project.project_id
				),
		)
	)
		throw new Error(
			t("market.quickInstall.fileExists", { name: file.filename }),
		);
	return [
		{
			...file,
			source,
			project_id: project.project_id,
			projectTitle: project.title,
			iconUrl: project.icon_url ?? undefined,
		},
	];
}
