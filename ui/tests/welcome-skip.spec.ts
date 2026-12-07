import { expect, test } from '@playwright/test';
import { startIpse, type Running } from './ipse.ts';

// The welcome guide's Skip, a button beside Continue (issue #383).
let ipse: Running;
test.afterEach(() => ipse.stop());

test('skipping a question is a button beside Continue, on the same line (issue #383)', async ({ page }) => {
	ipse = await startIpse('Inès Roux', 'fr', false, () => {}, true);
	await page.goto(ipse.url);
	await page.goto(`${ipse.origin}/welcome?step=city`);
	const next = await page.getByRole('button', { name: 'Continuer' }).boundingBox();
	const skip = await page.getByRole('button', { name: 'Passer' }).boundingBox();
	expect(next && skip).toBeTruthy();
	expect(Math.abs(next!.y + next!.height / 2 - (skip!.y + skip!.height / 2))).toBeLessThan(1);
	expect(Math.abs(next!.height - skip!.height)).toBeLessThan(1);
	await page.getByRole('button', { name: 'Passer' }).click();
	await expect(page.getByLabel('Que faites-vous dans la vie ?')).toBeVisible();
});
