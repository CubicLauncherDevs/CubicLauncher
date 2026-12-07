import type {
	DiagnosticHelp,
	DiagnosticHelpParams,
	NativeFix,
} from "#lib/api/diagnostics.js";
import { t } from "#lib/i18n/index.js";

const STEPS: Record<NativeFix, readonly string[]> = {
	updateLauncher: ["update"],
	repairInstance: ["repairOpen", "repairRun"],
	deleteNatives: ["nativesPath", "deleteFolder", "relaunch"],
};

export function helpVariants(
	help: DiagnosticHelp,
	params: DiagnosticHelpParams,
): { label: string; steps: string[] }[] {
	const values: Record<string, string | number> = { ...params };
	return help.variants.map((variant) => ({
		label: t(`diagnostics.help.${help.kind}.${variant}.title`),
		steps: STEPS[variant].map((step) =>
			t(`diagnostics.help.${help.kind}.steps.${step}`, values),
		),
	}));
}
