<script lang="ts">
	import ModalBase from "#lib/components/layout/ModalBase.svelte";
	import CubicLogo from "./CubicLogo.svelte";
	import { scopedImage } from "#lib/state/scopedMedia.js";
	import Icon from "#lib/icons/Icon.svelte";
	import Loading from "#lib/icons/Loading.svelte";
	import { SvelteSet } from "svelte/reactivity";
	import { marketIconSrc } from "#lib/utils/marketIcons.js";
	import {
		hasBlockedDependency,
		isDependencySelected,
		selectedMissingDependencies,
		type ResolvedDependency,
	} from "#lib/utils/modDependencies.js";
	import type { DependencyPrompt } from "#lib/state/marketState.svelte.js";
	import { t } from "#lib/i18n/index.js";

	let {
		prompt,
		selectedOptionalKeys,
		onConfirm,
		onCancel,
		onToggleOptional,
		onEnableDependency,
	}: {
		prompt: DependencyPrompt | null;
		selectedOptionalKeys: ReadonlySet<string>;
		onConfirm: () => void;
		onCancel: () => void;
		onToggleOptional: (key: string) => void;
		onEnableDependency: (filename: string) => void;
	} = $props();
	const scopedImg = scopedImage();

	let open = $derived(prompt !== null);
	const brokenIcons = new SvelteSet<string>();
	const required = $derived(
		prompt
			? prompt.dependencies.filter(
					(dependency) =>
						dependency.kind === "required" &&
						!dependency.optionalAncestor,
				)
			: [],
	);
	const optional = $derived(
		prompt
			? prompt.dependencies.filter(
					(dependency) => dependency.kind === "optional",
				)
			: [],
	);
	const gated = $derived(
		prompt
			? prompt.dependencies.filter(
					(dependency) =>
						dependency.kind === "required" &&
						!!dependency.optionalAncestor,
				)
			: [],
	);
	const missing = $derived(
		prompt
			? selectedMissingDependencies(
					prompt.dependencies,
					selectedOptionalKeys,
				)
			: [],
	);
	const blocked = $derived(
		prompt
			? hasBlockedDependency(prompt.dependencies, selectedOptionalKeys)
			: false,
	);

	function sourceLabel(source: "modrinth" | "curseforge") {
		return source === "curseforge" ? "CurseForge" : "Modrinth";
	}

	function versionLabel(dependency: ResolvedDependency) {
		const type = dependency.version?.versionType;
		return type === "beta"
			? t("market.dependencies.beta")
			: type === "alpha"
				? t("market.dependencies.alpha")
				: t("market.dependencies.release");
	}

	function gatedBy(key: string) {
		return gated.filter(
			(dependency) => dependency.optionalAncestor === key,
		);
	}

	function markBroken(key: string) {
		brokenIcons.add(key);
	}
</script>

<ModalBase
	bind:open
	title={t("market.dependencies.title")}
	width="560px"
	scrollBody
	closeDisabled={prompt?.busy}
	onclose={onCancel}
>
	{#if prompt}
		<p class="dependency-lead">
			{t("market.dependencies.subtitle", {
				name: prompt.project.title,
			})}
		</p>

		{#snippet dependencyRow(
			dependency: ResolvedDependency,
			selectable: boolean,
			nested = false,
		)}
			{@const iconSrc = marketIconSrc(dependency.icon)}
			{@const selected = isDependencySelected(
				dependency,
				selectedOptionalKeys,
			)}
			<li
				class="dependency-row"
				class:installed={dependency.installed}
				class:disabled={!!dependency.disabledFile}
				class:nested
				class:selected={selectable && selected}
				class:error={!dependency.installed &&
					!dependency.disabledFile &&
					!!dependency.error}
			>
				{#if selectable}
					<input
						type="checkbox"
						checked={selected || dependency.installed}
						disabled={prompt.busy ||
							dependency.installed ||
							(!selected &&
								(!!dependency.disabledFile ||
									!dependency.version ||
									!!dependency.error))}
						onchange={() => onToggleOptional(dependency.key)}
						aria-label={t("market.dependencies.select", {
							name: dependency.title,
						})}
					/>
				{:else}
					<span class="dependency-lock" aria-hidden="true">
						<Icon name="ui:lock" size={13} />
					</span>
				{/if}
				<span class="dependency-icon">
					{#if iconSrc && !brokenIcons.has(dependency.key)}
						<img
							use:scopedImg={iconSrc}
							alt=""
							loading="lazy"
							decoding="async"
							onerror={() => markBroken(dependency.key)}
						/>
					{:else}
						<CubicLogo />
					{/if}
				</span>
				<span class="dependency-info">
					<strong class="dependency-title">{dependency.title}</strong>
					<span class="dependency-meta">
						{sourceLabel(dependency.source)}
						{#if dependency.installed}
							· {t("market.dependencies.installed")}
						{:else if dependency.disabledFile}
							· {t("market.dependencies.disabled")}
						{:else if dependency.version}
							· {dependency.version.versionNumber}
							· {versionLabel(dependency)}
						{:else if dependency.error}
							· {dependency.error}
						{/if}
					</span>
					{#if dependency.pinnedMismatch && dependency.version}
						<span class="dependency-warning">
							{t("market.dependencies.pinnedMismatch", {
								version: dependency.version.versionNumber,
							})}
						</span>
					{/if}
				</span>
				{#if dependency.disabledFile}
					<button
						type="button"
						class="dependency-enable"
						disabled={prompt.busy}
						onclick={() => {
							if (dependency.disabledFile) {
								onEnableDependency(dependency.disabledFile);
							}
						}}
					>
						{t("market.dependencies.enable")}
					</button>
				{/if}
				<span
					class="dependency-status"
					class:success={dependency.installed}
					class:warning={!!dependency.disabledFile}
					class:muted={selectable &&
						!selected &&
						!dependency.installed}
					class:failure={!dependency.installed &&
						!dependency.disabledFile &&
						!!dependency.error}
				>
					{#if dependency.installed}
						<Icon name="ui:check-circle" size={14} />
						{t("market.dependencies.installed")}
					{:else if dependency.disabledFile}
						<Icon name="ui:status-warning" size={14} />
						{t("market.dependencies.disabled")}
					{:else if dependency.error}
						<Icon name="ui:error" size={14} />
						{t("market.dependencies.unavailable")}
					{:else if selectable && !selected}
						{t("market.dependencies.optional")}
					{:else}
						<Icon name="ui:download" size={14} />
						{t("market.dependencies.willInstall")}
					{/if}
				</span>
			</li>
		{/snippet}

		{#if required.length > 0}
			<h4 class="dependency-section">
				{t("market.dependencies.requiredSection")}
			</h4>
			<ul class="dependency-list">
				{#each required as dependency (dependency.key)}
					{@render dependencyRow(dependency, false)}
				{/each}
			</ul>
		{/if}

		{#if optional.length > 0}
			<h4 class="dependency-section">
				{t("market.dependencies.optionalSection")}
			</h4>
			<ul class="dependency-list">
				{#each optional as dependency (dependency.key)}
					{@render dependencyRow(dependency, true)}
					{#each gatedBy(dependency.key) as child (child.key)}
						{#if isDependencySelected(child, selectedOptionalKeys)}
							{@render dependencyRow(child, false, true)}
						{/if}
					{/each}
				{/each}
			</ul>
		{/if}

		{#if prompt.dependencies.length === 0}
			<p class="dependency-empty">
				{t("market.dependencies.none")}
			</p>
		{/if}
		{#if blocked}
			<p class="dependency-error" role="alert">
				{t("market.dependencies.blocked")}
			</p>
		{/if}
		{#if prompt.error}
			<p class="dependency-error" role="alert">{prompt.error}</p>
		{/if}
	{:else}
		<p class="dependency-lead">{t("market.dependencies.loading")}</p>
	{/if}

	{#snippet footer()}
		<button
			type="button"
			class="dependency-btn secondary"
			disabled={prompt?.busy}
			onclick={onCancel}
		>
			{t("common.cancel")}
		</button>
		<button
			type="button"
			class="dependency-btn primary"
			disabled={!prompt || prompt.busy || blocked}
			onclick={onConfirm}
		>
			{#if prompt?.busy}
				<Loading class="dependency-spinner" />
			{/if}
			{t("market.dependencies.install", { count: missing.length + 1 })}
		</button>
	{/snippet}
</ModalBase>

<style>
	.dependency-lead {
		margin: 0;
		font-size: 0.85rem;
		line-height: 1.5;
		color: var(--text-secondary);
	}

	.dependency-section {
		margin: 4px 0 0;
		font-size: 0.68rem;
		font-weight: 700;
		text-transform: uppercase;
		letter-spacing: 0.8px;
		color: var(--text-secondary);
	}

	.dependency-list {
		display: flex;
		flex-direction: column;
		gap: 6px;
		margin: 0;
		padding: 0;
		list-style: none;
	}

	.dependency-row {
		display: flex;
		align-items: center;
		gap: 9px;
		min-width: 0;
		padding: 8px 10px;
		background: var(--surface-input);
		border: var(--border-width) solid var(--border);
		border-radius: var(--border-radius-sm);
	}

	.dependency-row.nested {
		margin-left: 26px;
		background: var(--surface-card);
	}

	.dependency-row.selected {
		border-color: color-mix(in srgb, var(--accent) 35%, var(--border));
	}

	.dependency-row.installed {
		border-color: color-mix(
			in srgb,
			var(--color-success) 25%,
			var(--border)
		);
	}

	.dependency-row.error {
		border-color: color-mix(in srgb, var(--color-error) 30%, var(--border));
	}

	.dependency-row.disabled {
		border-color: color-mix(
			in srgb,
			var(--color-warning) 30%,
			var(--border)
		);
	}

	.dependency-row input[type="checkbox"] {
		width: 15px;
		height: 15px;
		flex-shrink: 0;
		accent-color: var(--accent);
		cursor: pointer;
	}

	.dependency-row input[type="checkbox"]:disabled {
		cursor: not-allowed;
		opacity: 0.6;
	}

	.dependency-lock {
		display: inline-flex;
		flex-shrink: 0;
		color: var(--text-secondary);
	}

	.dependency-icon {
		width: 32px;
		height: 32px;
		flex-shrink: 0;
		display: flex;
		align-items: center;
		justify-content: center;
		overflow: hidden;
		border-radius: var(--border-radius-sm);
		background: var(--surface-card);
		border: var(--border-width) solid var(--border);
	}

	.dependency-icon img {
		width: 100%;
		height: 100%;
		object-fit: contain;
	}

	.dependency-icon :global(svg) {
		width: 20px;
		height: 20px;
	}

	.dependency-info {
		display: flex;
		flex-direction: column;
		gap: 2px;
		min-width: 0;
		flex: 1;
	}

	.dependency-title {
		font-size: 0.82rem;
		color: var(--text-primary);
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}

	.dependency-meta {
		font-size: 0.72rem;
		color: var(--text-secondary);
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}

	.dependency-warning {
		font-size: 0.7rem;
		line-height: 1.4;
		color: var(--color-warning);
	}

	.dependency-status {
		display: inline-flex;
		align-items: center;
		gap: 4px;
		flex-shrink: 0;
		font-size: 0.7rem;
		font-weight: 700;
		color: var(--text-secondary);
	}

	.dependency-status.success {
		color: var(--color-success);
	}

	.dependency-status.warning {
		color: var(--color-warning);
	}

	.dependency-status.failure {
		color: var(--color-error);
	}

	.dependency-status.muted {
		opacity: 0.7;
		font-weight: 600;
	}

	.dependency-enable {
		flex-shrink: 0;
		padding: 4px 8px;
		font: inherit;
		font-size: 0.7rem;
		font-weight: 700;
		color: var(--text-primary);
		background: var(--surface-card);
		border: var(--border-width) solid var(--border);
		border-radius: var(--border-radius-sm);
		cursor: pointer;
	}

	.dependency-enable:hover:not(:disabled) {
		background: var(--surface-hover);
	}

	.dependency-enable:disabled {
		opacity: 0.55;
		cursor: wait;
	}

	.dependency-empty {
		margin: 0;
		font-size: 0.8rem;
		color: var(--text-secondary);
	}

	.dependency-error {
		margin: 0;
		font-size: 0.75rem;
		color: var(--color-error);
		overflow-wrap: anywhere;
	}

	.dependency-btn {
		display: inline-flex;
		align-items: center;
		gap: 6px;
		padding: 8px 14px;
		border: none;
		border-radius: var(--border-radius-sm);
		font: inherit;
		font-size: 0.78rem;
		font-weight: 700;
		cursor: pointer;
	}

	.dependency-btn.secondary {
		background: var(--surface-input);
		color: var(--text-primary);
		border: var(--border-width) solid var(--border);
	}

	.dependency-btn.secondary:hover:not(:disabled) {
		background: var(--surface-hover);
	}

	.dependency-btn.primary {
		background: var(--accent);
		color: var(--accent-text);
	}

	.dependency-btn.primary:hover:not(:disabled) {
		background: var(--accent-hover);
	}

	.dependency-btn:disabled {
		opacity: 0.55;
		cursor: not-allowed;
	}

	:global(.dependency-spinner) {
		width: 14px;
		height: 14px;
	}

	button:focus-visible,
	input:focus-visible {
		outline: 2px solid var(--accent);
		outline-offset: 2px;
	}
</style>
