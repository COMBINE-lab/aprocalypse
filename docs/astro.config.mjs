// @ts-check
import { defineConfig } from 'astro/config';
import starlight from '@astrojs/starlight';

// Published to the `gh-pages` branch and served at https://combine-lab.github.io/aprocalypse/
// (see .github/workflows/deploy-docs.yml). Links between pages include the `/aprocalypse` base.
export default defineConfig({
	site: 'https://combine-lab.github.io',
	base: '/aprocalypse',
	integrations: [
		starlight({
			title: 'aPRocalypse',
			description:
				'Local-first pull request triage for maintainers of open-source scientific software.',
			logo: {
				src: './public/logo-icon.png',
				alt: 'aPRocalypse',
			},
			favicon: '/logo-icon.png',
			social: [
				{
					icon: 'github',
					label: 'GitHub',
					href: 'https://github.com/COMBINE-lab/aprocalypse',
				},
			],
			editLink: {
				baseUrl: 'https://github.com/COMBINE-lab/aprocalypse/edit/main/docs/',
			},
			customCss: ['./src/styles/custom.css'],
			sidebar: [
				{
					label: 'Getting started',
					items: [
						{ label: 'Installation', slug: 'getting-started/installation' },
						{ label: 'Quickstart & demo sandbox', slug: 'getting-started/quickstart' },
					],
				},
				{
					label: 'Guides',
					items: [
						{ label: 'Triage workflow & AST scanner', slug: 'guides/triage-workflow' },
						{ label: 'Composable rule packs', slug: 'guides/composable-rules' },
						{ label: 'Validation gates & hooks', slug: 'guides/validation-gates' },
						{ label: 'AI providers & worktrees', slug: 'guides/ai-providers' },
					],
				},
				{
					label: 'Tools',
					items: [
						{ label: 'Provenance lookup', slug: 'provenance' },
					],
				},
				{
					label: 'Reference',
					items: [
						{ label: 'Rule pack YAML schema', slug: 'reference/rules-schema' },
						{ label: 'CLI and HTTP API', slug: 'reference/cli-and-api' },
						{
							label: 'GitHub repository',
							link: 'https://github.com/COMBINE-lab/aprocalypse',
							attrs: { target: '_blank' },
						},
					],
				},
			],
		}),
	],
});
