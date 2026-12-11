<script lang="ts">
	import ModalBase from "#lib/components/layout/ModalBase.svelte";
	import CubicLogo from "./CubicLogo.svelte";
	import Icon from "#lib/icons/Icon.svelte";
	import Loading from "#lib/icons/Loading.svelte";
	import { SvelteSet } from "svelte/reactivity";
	import { marketIconSrc } from "#lib/utils/marketIcons.js";
	import {
		hasBlockedDependency,
		missingRequiredDependencies,
	} from "#lib/utils/modDependencies.js";
	import type { DependencyPrompt } from "#lib/state/marketState.svelte.js";
	import { t } from "#lib/i18n/index.js";

	let {
		prompt,
		onConfirm,
		onCancel,
		onEnableDependency,
	}: {
		prompt: DependencyPrompt | null;
		onConfirm: () => void;
		onCancel: () => void;
		onEnableDependency: (filename: string) => void;
	} = $props();

	let open = $derived(prompt !== null);
	const brokenIcons = new SvelteSet<string>();
	const missing = $derived(
		prompt ? missingRequiredDependencies(prompt.dependencies) : [],
	);
	const blocked = $derived(
		prompt ? hasBlockedDependency(prompt.dependencies) : false,
	);

	function sourceLabel(source: "modrinth" | "curseforge") {
		return source === "curseforge" ? "CurseForge" : "Modrinth";
	}

	function markBroken(key: string) {
		brokenIcons.add(key);
	}
</script>

<ModalBase
	bind:open
	title={t("market.dependencies.title")}
	width="520px"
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
		{#if prompt.dependencies.length > 0}
			<ul class="dependency-list">
				{#each prompt.dependencies as dependency (dependency.key)}
					{@const iconSrc = marketIconSrc(dependency.icon)}
					<li
						class="dependency-row"
						class:installed={dependency.installed}
						class:disabled={!!dependency.disabledFile}
						class:error={!dependency.installed &&
							!dependency.disabledFile &&
							!!dependency.error}
					>
						<span class="dependency-icon">
							{#if iconSrc && !brokenIcons.has(dependency.key)}
								<img
									src={iconSrc}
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
							<strong class="dependency-title"
								>{dependency.title}</strong
							>
							<span class="dependency-meta">
								{sourceLabel(dependency.source)}
								{#if dependency.installed}
									· {t("market.dependencies.installed")}
								{:else if dependency.disabledFile}
									· {t("market.dependencies.disabled")}
								{:else if dependency.version}
									· {dependency.version.versionNumber}
								{:else if dependency.error}
									· {dependency.error}
								{/if}
							</span>
						</span>
						{#if dependency.disabledFile}
							<button
								type="button"
								class="dependency-enable"
								disabled={prompt.busy}
								onclick={() => {
									if (dependency.disabledFile) {
										onEnableDependency(
											dependency.disabledFile,
										);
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
							{:else}
								<Icon name="ui:download" size={14} />
								{t("market.dependencies.willInstall")}
							{/if}
						</span>
					</li>
				{/each}
			</ul>
		{:else}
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
		gap: 10px;
		min-width: 0;
		padding: 9px 10px;
		background: var(--surface-input);
		border: var(--border-width) solid var(--border);
		border-radius: var(--border-radius-sm);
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

	.dependency-icon {
		width: 34px;
		height: 34px;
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
		width: 22px;
		height: 22px;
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

	.dependency-status.failure {
		color: var(--color-error);
	}

	.dependency-status.warning {
		color: var(--color-warning);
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

	button:focus-visible {
		outline: 2px solid var(--accent);
		outline-offset: 2px;
	}
</style>
