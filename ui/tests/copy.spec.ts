import { expect, test } from '@playwright/test';
import { startIpse, type Running } from './ipse.ts';

// The Copy buttons when connecting another AI (issue #386): the Clipboard API is refused
// by some web views and missing on `ipse serve` over plain HTTP.
let ipse: Running;
test.afterEach(() => ipse.stop());

async function connectAnother(page: import('@playwright/test').Page) {
	await page.goto(`${ipse.origin}/ais`);
	await page.getByRole('button', { name: 'Connecter une IA' }).first().click();
	await page.getByRole('radio', { name: 'Une autre application' }).check();
	await page.getByLabel('Son nom', { exact: true }).first().fill('Jan');
	await page.getByRole('button', { name: 'Connecter', exact: true }).click();
}

test('Copy works without the Clipboard API', async ({ page, context }) => {
	await context.grantPermissions(['clipboard-read', 'clipboard-write']);
	ipse = await startIpse();
	await page.addInitScript(() => Object.defineProperty(navigator, 'clipboard', { value: undefined, configurable: true }));
	await page.goto(ipse.url);
	await connectAnother(page);
	const code = (await page.getByLabel('IPSE_TOKEN', { exact: true }).textContent())!.trim();
	await page.getByRole('button', { name: 'Copier (IPSE_TOKEN)' }).click();
	await expect(page.getByRole('button', { name: 'Copier (IPSE_TOKEN)' })).toHaveText('Copié');
	await page.evaluate(() => delete (navigator as { clipboard?: unknown }).clipboard);
	expect(await page.evaluate(() => navigator.clipboard.readText())).toBe(code);
});

test('when nothing can copy, the text is selected and the button says how', async ({ page }) => {
	ipse = await startIpse();
	await page.addInitScript(() => {
		Object.defineProperty(navigator, 'clipboard', { value: undefined, configurable: true });
		document.execCommand = () => false;
	});
	await page.goto(ipse.url);
	await connectAnother(page);
	await page.getByRole('button', { name: 'Copier (IPSE_TOKEN)' }).click();
	await expect(page.getByRole('button', { name: 'Copier (IPSE_TOKEN)' })).toHaveText('Sélectionné : ⌘C ou Ctrl+C');
	const code = (await page.getByLabel('IPSE_TOKEN', { exact: true }).textContent())!.trim();
	expect(await page.evaluate(() => getSelection()?.toString().trim())).toBe(code);
});
