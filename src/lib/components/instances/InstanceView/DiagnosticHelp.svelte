<script lang="ts">
	import type {
		DiagnosticHelp,
		DiagnosticHelpParams,
	} from "#lib/api/diagnostics.js";
	import { getSharedDirInfo } from "#lib/api/storageLocation.js";
	import { t } from "#lib/i18n/index.js";
	import { helpVariants } from "./diagnosticHelp.js";

	let {
		help,
		version,
		onopenNatives,
	}: { help: DiagnosticHelp; version: string; onopenNatives: () => void } =
		$props();

	// La ruta sale del directorio compartido configurado, no de una plantilla:
	// puede estar movido a otra unidad.
	let nativesDir = $state("");
	$effect(() => {
		let alive = true;
		getSharedDirInfo()
			.then((info) => {
				if (alive) nativesDir = `${info.current_dir}/natives`;
			})
			.catch(() => {});
		return () => {
			alive = false;
		};
	});

	const params = $derived<DiagnosticHelpParams>({ version, nativesDir });
	const variants = $derived(helpVariants(help, params));
</script>

<div class="help">
	<p class="help-title">{t("diagnostics.help.title")}</p>
	<ol class="variants">
		{#each variants as variant (variant.label)}
			<li>
				<p class="variant-title">{variant.label}</p>
				<ol class="steps">
					{#each variant.steps as step (step)}
						<li>{step}</li>
					{/each}
				</ol>
			</li>
		{/each}
	</ol>
	<button type="button" class="ghost" onclick={onopenNatives}>
		{t("diagnostics.help.openNatives")}
	</button>
</div>

<style>
	.help {
		margin-top: 8px;
		padding: 9px 11px;
		border: 1px dashed var(--border);
		border-radius: var(--border-radius-sm);
		background: var(--surface-subtle);
	}
	.help-title {
		margin: 0 0 6px;
		font-size: 0.66rem;
		font-weight: 600;
		letter-spacing: 0.06em;
		text-transform: uppercase;
		color: var(--text-tertiary);
	}
	.variants,
	.steps {
		margin: 0;
		padding-left: 16px;
		display: flex;
		flex-direction: column;
		gap: 4px;
	}
	.variants {
		gap: 8px;
	}
	.steps {
		padding-left: 18px;
		color: var(--text-secondary);
		font-size: 0.74rem;
		line-height: 1.45;
		overflow-wrap: anywhere;
	}
	.variant-title {
		margin: 0;
		font-weight: 600;
	}
	.ghost {
		margin-top: 8px;
		height: 24px;
		padding: 0 9px;
		background: transparent;
		border: 1px solid var(--border);
		border-radius: var(--border-radius-sm);
		color: var(--text-secondary);
		font: inherit;
		font-size: 0.72rem;
		cursor: pointer;
	}
	.ghost:hover:not(:disabled) {
		color: var(--text-primary);
		border-color: var(--border-hover);
	}
	.ghost:disabled {
		opacity: 0.45;
		cursor: not-allowed;
	}
</style>
